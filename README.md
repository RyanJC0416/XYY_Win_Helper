# XYY_Win_Helper

Windows 原生一体化开发者工作台（**Tauri 2**：Rust 后端 + 精装 React/Tailwind 桌面界面 + Windows 适配零依赖 Python 后端），面向 ProjectXYY 日常策划与开发工作流。

## 功能模块

1. **总览 (`Ctrl+1`)**：工作区与 Perforce 概览、`Unity.exe` 进程检测/强杀与 `Temp` 清理、Unity MCP (`tz-unity`) 一键自愈/多 IDE 部署、灵枢原生工具箱直启（`QAGMPanel.exe` / `PSP_CS.exe`）。
2. **导表工具 (`Ctrl+2`)**：大表切页无公式拆小表、Windows 原生 `win-x64/BinCmd.exe` 校验生成、`--watch` 实时监听与结构化诊断面板。
3. **提交工具 (`Ctrl+3`)**：Pending CL 管理、Reconcile 扫描未检出变更、Sync 拉新与冲突 Force Get、CheckServer 提测/提交、从 TAPD 一键填入规范 CL 描述。
4. **TAPD 看板 & 置顶浮窗 (`Ctrl+4`)**：原生 OAuth 2.0 PKCE 浏览器授权、MCP 同步需求/任务/缺陷、一键状态流转（开始/完成）、复制 P4 提交描述，以及无边框可拖拽始终置顶桌面浮窗。
5. **QA 御令台 (`Ctrl+5`)**：自动发现本地 Unity QAGM Bridge (`127.0.0.1:8790~8799`)、批量混合 GM 指令与云端洞府预设同步、账号历史与传送点、战斗调试开关、NPC/实体属性与 Buff、任务与跳过演出、属性/LLM 实时监控。
6. **PSP 版本 (`Ctrl+6`)**：Windows 原生 OpenSSH 无黑框连接私服、15 秒锁自动续租、启停服、本地提交版本匹配升级、资源上传与动态命令按钮。
7. **打包版客户端 (`Ctrl+7`)**：HTTP Range 并发增量直写拉包（支持自动清理旧分支省空间）、原生直启 `summer_pc.exe`（分辨率/图形 API/附加参数）、内嵌 `Player.log` 实时过滤控制台。
8. **设置 (`Ctrl+8`)**：原生文件夹选择、Perforce 凭据、深浅色主题切换与 GitHub Releases 自动更新。

## 使用方式（Windows 绿色便携包）

1. 从 GitHub Releases 下载 `XYY_Win_Helper_win64.zip` 并解压到任意目录。
2. 双击运行 `XYY_Win_Helper.exe`（使用 Windows 系统自带 WebView2 渲染，压缩包内已内置官方便携版 Python 3.11，无需额外装环境）。
3. 首次打开前往「设置」选择工作区 `client\unity` 目录即可；所有配置保存在本机 `%APPDATA%\XYY_Win_Helper\config.json`。

## 本地开发与构建

```bash
npm install
npm run build
cd src-tauri && cargo test && cargo build --release
```

> 本仓库不包含任何内网 IP、账号密码或个人路径，所有项目配置均在运行期动态读取自用户本机工作区与 `%APPDATA%\XYY_Win_Helper\`。
