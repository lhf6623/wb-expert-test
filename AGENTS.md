# AGENTS.md

给在这个仓库里干活的编码代理（Codex / Claude / DSH 等）的约定。先看这一条，再看别的。

## 铁律：默认不打包

- **不要**跑 `pnpm build`、`tauri build`、`pnpm dist`。
  它们会做完整的 Rust release 编译 + NSIS 安装包（约 2–3 分钟），**只有用户明确要求**
  （“打包 / 出安装包 / 发版 / 更新 exe / 给别人一份”）时才执行。
- 改完前端不需要打包：dev 窗口热更新就能看到结果。
- 也不要每次改完就重启/替换用户正在用的 release 实例。
- `pnpm build:web`（vue-tsc + vite）**不是**打包，约 1–2 秒，改完可以跑，用来做类型检查和更新 `dist/`。
- `dist/` 是生成物，不要手改。

## 开发循环（默认走这条）

```powershell
pnpm install          # 首次
pnpm dev              # tauri dev：Vite(5273) + debug 窗口，前端保存即热更新
```

- 只调样式、不碰后端时：`pnpm dev:web`，浏览器开 http://127.0.0.1:5273 。
  但此时没有 Tauri `invoke`，页面会提示“调用本地命令失败”，数据是空的，只适合看布局。
- 类型检查：`pnpm build:web`（内部是 `vue-tsc --noEmit && vite build`）。
- Vite 端口固定 **5273**（5173 被本机别的应用占着），`vite.config.ts` 和 `tauri.conf.json` 的 `devUrl` 要一致，不要随手改。

### 单实例 / 托盘的坑

- 应用带 `tauri-plugin-single-instance`：已经有实例在跑时，再启动只会把旧窗口叫回来，新实例直接退出。
  所以用 `pnpm dev` 验证前，先确认没有旧实例；**如果用户正在用 release 版，先问一句再关**。
- 关窗口 ≠ 退出：窗口会收进系统托盘，进程、当前批次、自动循环都继续跑。
  真退出走托盘菜单“退出”，或 `Stop-Process -Name wb-expert-lab`。
- 崩溃日志：`%APPDATA%\cn.wbtest.expertlab\app.log`。

## 验证 UI：截图，不要打包

需要看真实渲染时，用 debug 窗口开放 WebView2 调试端口（release 版会裁掉这段逻辑）：

```powershell
$env:WB_WEBVIEW_ARGS='--remote-debugging-port=9222'
pnpm dev
# 另开终端，确认页面在：
Invoke-WebRequest -UseBasicParsing http://127.0.0.1:9222/json
```

然后用任意 CDP 客户端发 `Page.captureScreenshot` 存图；本仓库自带的探针就是干这个的：

```powershell
# 已有 release 产物时直接跑（这个仓库一般已经有）
.\src-tauri\target\release\cdp_probe.exe 9222 shot.png

# 没有的话构建一次（debug 就够，别为此打整包）
cargo build --manifest-path .\src-tauri\Cargo.toml --bin cdp_probe
.\src-tauri\target\debug\cdp_probe.exe 9222 shot.png
```

- 想测窄屏/深色：用 `Emulation.setDeviceMetricsOverride` 和
  `Emulation.setEmulatedMedia`（`prefers-color-scheme: dark`），不用改窗口大小。
- 改完 SFC 的 `<style>` 如果页面还是旧样式（Vite 偶尔没发 style 热更新）：再改一下文件触发一次 HMR，或刷新页面；
  不要为此去打包。
- 截图/临时对比图放在仓库外（例如 `%TEMP%`），**不要提交**。
- 验证完把调试用的临时 DOM 改动还原（刷新页面即可），不要留在用户界面上。

## 别误触发真实自动化

“开始测试”和“自动循环”开关会真的通过 CDP 驱动 WorkBuddy：召唤专家、发送语句、消耗额度。

- 只做视觉/样式验证时，**不要点这两个按钮**；需要“运行中”“循环开启”等状态时，在 DevTools 里临时改 DOM/class 截图即可。
- 要跑真实流程，先确认 WorkBuddy 已带调试端口启动，并且是用户明确要求或同意的。
- 不要为了测试去杀用户的 WorkBuddy 进程。

## 何时才打包

只有用户明确要求发版/安装包时：

```powershell
pnpm build    # -> src-tauri\target\release\wb-expert-lab.exe
              #    和 src-tauri\target\release\bundle\nsis\*_x64-setup.exe
```

- 打包前先停掉正在运行的实例；打包后确认退出码为 0，并报告产物路径。
- 打包后**不要顺手启动** release exe 或替换用户正在用的版本，除非用户要求。
- `pnpm dist`（便携版）同理，按需执行。

## 代码约定

- Vue 3.5 + TypeScript，一律 `<script setup lang="ts">`；2 空格缩进，不写分号；UI 文案用中文。
- 前后端契约要一起改：`src/api/types.ts` ↔ `src-tauri/src/models.rs`。
- 样式优先用 `src/assets/main.css` 里的 token（`--panel` / `--line` / `--brand` / `--text-2`…）；
  改样式要同时检查浅色与 `prefers-color-scheme: dark`。
- 文案从简：页面别处已经说过的提示不要重复写（用户明确要求过“能删就删”）。
- 不新增依赖；不改 `package.json` 的脚本名。
- 不动用户数据：`%APPDATA%\cn.wbtest.expertlab\{config.json,data\runs.json}`。
  需要测试持久化时用 `WB_CONFIG_PATH` / `WB_DATA_DIR` 指向临时目录。
- 不主动 `git commit`；工作区可能已有用户未提交的改动，不要回滚或覆盖。

## 命令速查

| 目的 | 命令 | 说明 |
| --- | --- | --- |
| 开发（默认） | `pnpm dev` | Vite + debug 窗口，热更新 |
| 只调前端 | `pnpm dev:web` | 5273，无 invoke |
| 类型检查 | `pnpm build:web` | 秒级，改完可以跑 |
| 看真实界面 | `$env:WB_WEBVIEW_ARGS='--remote-debugging-port=9222'; pnpm dev` | 另开终端用 cdp_probe 截图 |
| 发版打包 | `pnpm build` | **仅用户明确要求时** |
| 便携版 | `pnpm dist` | **仅用户明确要求时** |
