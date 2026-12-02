# WorkBuddy 专家回归测试台

把「改完专家 → 去市场搜名字 → 找专家 → 召唤 → 输入测试语句 → 发送 → 看回答」这一整套动作，
收敛成 **一个按钮** 或 **一条命令**。

## 它是怎么工作的

WorkBuddy 是 Electron 应用。用「自动化调试端口」启动它之后，脚本可以像浏览器 DevTools 一样
直接操作它的界面：按文字找按钮、点按钮、往输入框里打真实键盘输入。
所以不依赖屏幕坐标，也不怕窗口挪位置、分辨率变化。

流程（每一步都有超时和明确报错）：

1. 连上 WorkBuddy 界面（CDP，只监听 127.0.0.1）
2. 打开「专家·技能·连接器」→ 搜索框输入专家名
3. 点开专家卡片 → 点「召唤」
4. 清掉召唤时预填的默认提示词，换成你的测试语句
5. 点「发送」→ 等生成结束（等「已完成」状态出现且正文不再变化）
6. 取回回答并存档，同时截图留证

## 用起来

### 1) 首次准备：用「自动化通道」启动 WorkBuddy

双击 **启动WorkBuddy-自动化版.cmd**

它会给 WorkBuddy 加上 --remote-debugging-port=9333 再启动（端口只绑定 127.0.0.1）。
以后开机后用这个图标启动即可；WorkBuddy 正在普通模式运行时，测试台里点「重启 WorkBuddy」也能一键切换。

### 2) 界面版（推荐）

双击 **启动测试台.cmd** → 浏览器打开 http://127.0.0.1:8765

- 左边选专家（自动读取已安装的专家）、写测试语句，点「开始测试」
- 右边实时显示进度、专家回答、界面截图，可复制 / 复用 / 删除
- 常用测试语句可以「存为常用」，下次一点就填
- Ctrl/Cmd + Enter 直接开跑

### 3) 命令行版

    wbtest.cmd "广东 2026 历史类 580 分、位次 7000，历政地，想读法学和财会。"
    wbtest.cmd "只回一句话：收到" "高考志愿专业咨询师"

## 常见问题

**提示「自动化通道未开启」**
WorkBuddy 不是用自动化通道启动的。点界面上的「重启 WorkBuddy」，或双击 启动WorkBuddy-自动化版.cmd。重启不会丢会话记录。

**WorkBuddy 一闪就退 / 打不开**
启动它的那个命令行里带着 ELECTRON_RUN_AS_NODE=1 时，Electron 会退化成 node 运行并直接退出。
本目录的 .cmd 已经清掉这个变量；从开始菜单正常打开也不受影响。

**改完专家后测的还是旧版本？**
本工具测的是「市场里那一位专家」——也就是专家详情页里显示的那一版（详情页能看到 ID 和版本号）。
如果刚改完还没发布 / 市场里还没更新，召唤到的仍是旧版本。

## 目录

- server.mjs  本地服务（API + 静态页面）
- public/     界面（index.html / style.css / app.js）
- lib/cdp.mjs        极简 CDP 客户端
- lib/wb.mjs         页面操作原语（按文字找/点、真实输入、等待）
- lib/proc.mjs       WorkBuddy 进程探测（tasklist → powershell 兜底）
- lib/automation.mjs 测试流程编排
- src/              新界面（Vue 3 + TS + Vite）：api/ 类型化客户端、composables/ 状态、components/ 组件
- scripts/           资源同步 / 免安装版刷新
- data/runs.json     历史记录；data/shots/ 截图
- config.json        默认专家、常用语句、端口
## 前端（Vue 3 + TS + Vite，迁移中）

新界面在 `src/`，结构：

    src/api/          类型化客户端（client.ts）与后端契约（types.ts）
    src/composables/  useAppState（轮询 + 动作）、useDraft（表单草稿）、useToast
    src/components/   TopBar / StatusPills / ExeBanner / NoticeBanner /
                      RunForm / PromptChips / AutoLoopPanel / RunList / RunCard / ToastHost
    src/assets/       设计令牌与共享原子样式（.btn / .pill / .badge / 表单控件）

    npm run dev:web     # Vite 5173，自动代理 /api、/shots 到 127.0.0.1:8765
    npm run build:web   # vue-tsc --noEmit + vite build → dist/

迁移完成前，Node 服务与 Tauri 窗口仍然加载旧界面 `public/`。

## 桌面版（Tauri 打包）

`src-tauri/` 是 Tauri 2 桌面壳：启动时自动拉起内置的 Node 服务（自带 node 运行时，不依赖系统 node），
在原生窗口里打开测试台界面；关窗时服务一起退出。

已构建好的产物：

| 产物 | 路径 | 说明 |
| --- | --- | --- |
| 安装包 | `src-tauri/target/release/bundle/nsis/WorkBuddy-Expert-Lab_0.1.0_x64-setup.exe` | 26.7 MB，按当前用户安装 |
| 便携版 | `dist-app/` | 免安装，双击 `wb-expert-lab.exe` 即用（整个文件夹一起拷走） |

从仓库克隆后（`wbnode.exe` 和打包资源副本都不在仓库里）：

    npm install
    npm run setup     # 补齐内置 node + 从源码同步 resources
    npm run build     # 会先自动 setup，再打包

开发/调试（不需要打包）直接用系统 node：

    node server.mjs          # 只起后端，浏览器打开 http://127.0.0.1:8765
    npm run dev              # Tauri 开发模式（会自己起服务）

仓库里不放、构建时自动准备的东西：

| 东西 | 怎么来 |
| --- | --- |
| `src-tauri/resources/wbnode.exe` | `npm run setup`：优先复制本机 node，没有就从 npmmirror 下载固定版本 v26.12.1 并校验 |
| `src-tauri/resources/app/**` | `npm run setup`：从源码同步（以前手工复制，容易发出去旧代码） |
| `node_modules/`、`dist/`、`dist-app/`、`src-tauri/target/` | `npm install` / 构建产物 |
| `data/`、根目录截图 | 运行期数据，不进仓库 |

打包后运行细节：

- 用户数据（历史记录、截图、配置）在 `%APPDATA%\cn.wbtest.expertlab\`，升级/重装不丢
- 内置 `wbnode.exe` 作为本地服务进程，不依赖系统 node
- 桌面版只负责界面与流程，真正操作 WorkBuddy 的仍是 CDP，界面里可一键「重启 WorkBuddy」切换调试端口
## 已修复：启动时会弹出一个黑色控制台窗口

老版本桌面版启动时会弹出一个「Windows PowerShell / 命令行」黑窗，原因是：

1. 桌面壳拉起内置的 `wbnode.exe`（控制台子系统程序）时没加 `CREATE_NO_WINDOW`，Windows 就给它新建了一个控制台窗口；
2. 「切到 WorkBuddy / 在 WorkBuddy 中查看」原本是起一个 `powershell` 去调 `SetForegroundWindow`，也会开窗。

现在的处理：

- Rust 侧 `Command::creation_flags(CREATE_NO_WINDOW)` + 三路 stdio 全部 null，服务进程完全隐藏；
- 服务里所有子进程（`tasklist` / `taskkill` / 启动 WorkBuddy）统一 `windowsHide: true`；
- 窗口激活改成走 CDP 的 `Page.bringToFront`，不再拉任何外部进程。

装过旧版的话，卸载后装新版（或直接用 `dist-app` 便携版）。
## 已修复：一直卡在「测试运行中」 / 发出去的语句被拼接

**卡在运行中**：原来只认 `.cr-agent__completion-status` 上的「已完成」。某些会话里这个状态元素是空的，判定就永远不成立。
现在改成三重判定：无「停止」按钮 + 正文符合预期（不是「等待模型响应/思考中」）+ 正文稳定 6 秒；有状态元素时仍优先用它。
另外补了两道保险：

- 运行中会出现「取消」按钮，点了立即中断并把状态复位；
- 服务端看门狗：超过「超时时间 + 90 秒」自动中断，不会无限挂着；服务重启时残留的「运行中」记录会标成「已中断」。
- CDP 连接断开（WorkBuddy 被关/重启）会立刻报错，而不是挂死。

**语句被拼接**：召唤时会预填专家的默认提示词，原来是靠 DOM 选区覆盖，偶尔选区被重置就成了「你的语句 + 默认提示词」。
现在改成真正的 Ctrl+A（CDP 键盘事件）+ 覆盖输入，并且发送前校验输入框内容必须**完全等于**测试语句，不一致就清空重填一遍，仍不一致直接中止并报错——绝不会再把半截内容发出去。
## 结束判定：现在读界面自己的「已完成」标记

之前是靠猜（看按钮、看文字有没有变），所以会出现「明明答完了还显示测试中」。
抓了一轮 DOM 之后确认，WorkBuddy 在一条回复里会显示这几个阶段文案：

    ＜深度思考中＞ → ＜继续处理任务过程＞ → ＜已完成 22s＞

「已完成 Ns」就是官方的结束信号（另外还有 `conversation-finished-footer` 这个收尾节点，以及某些会话里的
`cr-agent__completion-status`）。现在判定优先级是：

1. 出现「已停止 / 已取消」→ 中断，报错
2. 出现「已完成 Ns」或收尾节点 → 结束，立刻取回答
3. 界面上三种标记都没有（极少见）→ 才退回到「正文稳定 12 秒」的兜底

顺带把阶段文案实时显示到界面上：运行中的那条记录会显示「等待专家回复 · 深度思考中」，
你一眼就能看出它是在思考、在跑工具，还是已经完成了。
## 自动循环（v0.2.0 新增）

左侧「自动循环」开关一打开，就不用再点按钮了。两种触发方式：

1. **专家文件一变就自动跑**（默认）：监听 `~/.workbuddy/plugins/marketplaces/experts/plugins`，
   专家重新下载/更新后（文件落盘）4 秒后自动开跑一轮。改完专家 → 更新到本地 → 自动测。
2. **每隔 N 秒跑一次**：适合挂着持续观察，最小 20 秒。

细节：

- 打开开关会立刻先跑一轮，之后再按规则继续
- 上一轮还没跑完时不会叠加，等这轮结束自动补一轮
- 连续 3 轮失败会自动停止，避免白烧额度
- 运行记录会累积，每一轮的结果都在右侧，可以逐条对比
- 关闭开关 / 关掉应用即停止（不会在后台偷偷跑）
## 常用语句（v0.2.5 ~ v0.2.7）

- 列表限高约 3 条，超出部分内部滚动，不会再挤压上面的输入框和下面的按钮
- 每条右侧有 `×` 可以单条删除，右上角「清空」一键清空全部
- 标题旁会显示条数，例如「常用语句 (11)」

> 0.2.7 顺带修了一个数据问题：配置文件里的常用语句曾被写成对象（`{value:[...]}`），导致读不出来、显示为空。
> 服务端现在只接受字符串数组，并兼容旧格式，不会再写坏。
## 换电脑 / 装在别的路径（v0.3.0）

WorkBuddy 的安装位置不再写死，按下面的顺序自动找：

1. 设置里填过的路径（`config.json` 的 `workbuddyExe`）
2. 注册表里 `workbuddy://` 协议登记的打开方式 —— 只要 WorkBuddy 装过，这里一定有
3. 注册表 `App Paths\\WorkBuddy.exe`
4. 常见目录：Program Files / Program Files (x86) / %LOCALAPPDATA%\\Programs\\WorkBuddy
5. 正在运行的 WorkBuddy 进程路径

找不到时界面顶部会出现一条提示，可以：

- 点「自动检测」再找一遍
- 点「浏览…」直接选那个 `WorkBuddy.exe`（选完记住）
- 或者手动把路径粘进去按回车

拷贝到别的电脑时注意：**整个 `dist-app` 文件夹一起拷**（`resources` 里带着内置 node 和页面，只拷 exe 是跑不起来的）。

## 换电脑后的状态判断与版本号（v0.3.1）

**「WorkBuddy 未启动」误报**：以前只靠 `tasklist` 判断进程，某些电脑上它被 PATH/安全策略挡住就会一直误报。
现在按下面的顺序判断，任何一条成立就算在运行：

1. 调试端口 `/json/list` 能连上（最可靠）
2. `%SystemRoot%\System32\tasklist.exe` 能查到 `WorkBuddy.exe`
3. PowerShell 的 `Get-Process` 能查到
4. 探测 WorkBuddy 安装路径时发现它正在运行

把鼠标停在顶栏那个「WorkBuddy 已启动 / 未启动」徽标上，会显示判断依据和探测失败原因。

**v0.0.0**：之前 `tauri.conf.json` 的 resources 漏了 `version.json`，打包后读不到就显示 0.0.0。
现在资源里带上了它，桌面壳还会额外传 `WB_APP_VERSION`，再兜底读 `version.json` / `package.json`。
（注意：修好的是**之后打的包**；已在别的电脑上装好的老版本需要重装一次。）

**数据不会无限涨**：测试记录最多 200 条、截图最多 200 张，超出的从旧到新清理；删掉一条记录会连它的截图一起删。

**改完源码记得同步资源**（否则打包出来还是旧代码）：

    npm run sync     # 同步到 src-tauri/resources/app
    npm run build    # 会先自动 sync，再打包
    npm run dist     # 从构建产物刷新免安装版 dist-app/
