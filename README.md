# WorkBuddy 专家回归测试台

把「改完专家 → 去市场搜名字 → 找专家 → 召唤 → 输入测试语句 → 发送 → 看回答」这一整套动作，
收敛成 **一个按钮** 或 **一条命令**。

## 技术栈

- **桌面壳 + 后端：Tauri 2（Rust）**。只有一个进程，没有 Node 运行时、没有本地 HTTP 服务。
- **前端：Vue 3.5 + TypeScript + Vite**，通过 Tauri `invoke` 调 Rust 命令。
- **驱动方式：CDP**。WorkBuddy 带 `--remote-debugging-port=9333` 启动后，Rust 直接连它的渲染进程，
  执行 JS、发真实键鼠事件——不依赖屏幕坐标，窗口挪位置、换分辨率都不影响。

## 它是怎么工作的

1. 连上 WorkBuddy 渲染进程（CDP :9333）
2. 打开「专家·技能·连接器」→ 搜索框输入专家名
3. 点开专家卡片 → 点「召唤」
4. 按界面上选的模型，把 WorkBuddy 的模型切过去（没选就沿用它当前的）
5. 清掉召唤时预填的默认提示词，换成你的测试语句
6. 点「发送」→ 等生成结束
7. 取回回答并存档

几个关键细节：

- **语句不会被拼接**：用真实 Ctrl+A（CDP 键盘事件）覆盖输入，发送前校验输入框内容必须**完全等于**测试语句，
  不一致就清空重填，仍不一致直接中止——绝不发半截内容出去。
- **结束判定**：以界面自己的「已完成 Ns」/ 收尾节点为准；出现「已停止/已取消」直接报错；
  两者都没有时才退回「正文稳定 12 秒」的兜底。
- **不会挂死**：每一步都有超时；服务端看门狗（超时 + 90 秒）会强制中断；CDP 断开立刻报错。
- **进程状态判断**：调试端口连得上就认定在运行；再用 sysinfo 查进程兜底，徽标悬停能看到判断依据。

## 用起来

### 准备：让 WorkBuddy 带着自动化通道启动

双击 **启动WorkBuddy-自动化版.cmd**（或在应用里点「重启 WorkBuddy」，它会自己探测安装位置并带调试端口启动）。

### 开发

    pnpm install
    pnpm dev           # tauri dev：自动起 Vite、编译 Rust、打开应用
                       # Vite 端口固定 5273（5173 留给本机别的应用），见 vite.config.ts + tauri.conf.json 的 devUrl

只调前端时：

    pnpm dev:web       # 只起 Vite（此时 invoke 不可用，页面数据会报"调用本地命令失败"）

### 打包（自己来）

    pnpm build         # tauri build → src-tauri/target/release/bundle/nsis/
    pnpm dist          # 可选：把 exe 复制到 dist-app/ 做便携版

> 用 npm 也行，脚本同名（`npm run dev` / `npm run build`）；仓库只保留 `pnpm-lock.yaml`。

## 目录

    src/                     前端：Vue 3 + TS
      api/                   类型化 invoke 客户端（types.ts 与 Rust models.rs 对应）
      composables/           useAppState（轮询+动作）、useDraft、useToast
      components/            TopBar / StatusPills / ExeBanner / RunForm / PromptChips /
                             AutoLoopPanel / RunList / RunCard / ToastHost
    tools/                   授权生成器（WinForms 小工具，作者本机用）
    src-tauri/src/           后端：Rust
      cdp.rs                 CDP 客户端（WebSocket + JSON-RPC）
      wb.rs                  注入页面的 DOM 助手 + 状态快照脚本
      automation.rs          10 步自动化编排、结束判定、取消、看门狗
      auto_loop.rs           自动循环（间隔排期 / 失败保护 / 补跑）
      env.rs                 环境探测、exe 定位、启动/重启 WorkBuddy
      commands.rs            Tauri 命令（前端 invoke 的入口）
      license.rs             授权：验签、机器码、到期判定、防时间回拨
      store.rs               记录与配置持久化
      experts.rs             读取本地已安装专家
      bin/license_gen.rs     发码工具（--features issuer，不进安装包）
    config.json              默认配置（首次运行写入用户目录）

## 数据位置

    %APPDATA%\cn.wbtest.expertlab\
      config.json        配置：专家名、常用语句、模型与模型清单、exe 路径、cdpPort、timeoutSec
      license.json       授权状态（已导入的授权码、试用起点、时间里程表）
      data\runs.json     测试记录（最多保留 1000 条；列表每次加载 50 条）
      app.log            启动/崩溃日志（GUI 程序没有控制台，崩溃看这里）

默认位置可以用环境变量覆盖（便携、隔离测试）：

    WB_CONFIG_PATH=D:\portable\config.json
    WB_DATA_DIR=D:\portable\data

## 多专家测试

专家可以添加多个（输入框里敲回车「添加」，选中项显示成带序号的 chips）。点一次「开始测试」会：

- 按 chips 的顺序**串行**跑：上一个专家完整跑完（成功或失败）才跑下一个
- 每个专家产生一条独立记录，头部显示「批次 2/3」
- 某个专家失败不影响后面的专家，全部结束后可以逐条看结果

配置里对应 `config.json` 的 `experts` 数组；旧版单值 `expert` 会自动迁移成单元素列表。

## 模型选择

WorkBuddy 的免费模型额度用完之后，任务跑到一半就接不下去。这里可以按轮次指定用哪个模型：

- 左侧「模型（在 WorkBuddy 里切换）」下拉：选中的值会在**每轮召唤专家之后、发送之前**切到 WorkBuddy 上；
  选「不切换」就完全不动 WorkBuddy，跟它当前显示的模型一致
- 「读取模型」：连上 WorkBuddy 后点一下，把它当下可选的模型（名字 + 倍率 + 「限时免费 / 订阅优先 / 夜间折扣」角标）
  抓回来存进配置，下拉里就有值了；模型上下架、改名之后再点一次刷新
- 切换是**强校验**的：点完之后 WorkBuddy 按钮上的模型名必须等于你选的那个，否则这一轮直接失败，
  提示里会列出当前可选的全部模型——不会静默跑在别的模型上，白烧额度或跑出对不上的结果
- 每张记录卡片头部会显示这一轮实际用的模型；自动循环的每一轮也用同一个模型

几点说明：

- 切换改的是 WorkBuddy 自己的模型选择（和你在 WorkBuddy 里点一样），所以**下一轮选「不切换」时，
  WorkBuddy 会停在上次切过去的那个模型上**
- 选中的模型存在 `config.json` 的 `model`，模型清单存在 `models`，下次打开还在
- 想省额度就挑倍率低的（「限时免费」是 0.00x）；带「订阅优先」的模型点下去可能因为没订阅而切不过去，会直接报错

## 自动循环

左侧「自动循环」开关一打开就会先跑一轮，之后按间隔继续：

- **每轮跑全部（选中的）专家**，串行执行；整批跑完再等配置的间隔
- 间隔按分钟，最小 1 分钟
- 上一轮还没跑完时不会叠加，等这轮结束自动补一轮
- 连续 3 轮有失败自动停止，避免白烧额度
- 关闭开关即停；**关窗口不会停**——收进系统托盘后继续跑（见下一节）

## 后台常驻（关窗口不退出）

关窗口 ≠ 退出。窗口会收进系统托盘，进程、当前批次和自动循环都照常继续：

| 操作 | 效果 |
| --- | --- |
| 托盘图标左键单击 / 菜单「显示测试台」 | 把窗口叫回来（最小化、隐藏都能还原） |
| 托盘菜单「开启 / 停止自动循环」 | 不用开窗口也能停循环 |
| 鼠标悬停托盘图标 | 显示「自动循环中（第 N 轮）」或「后台待命」 |
| 托盘菜单「退出」 | 真正退出程序 |
| 重复双击应用图标 | 不会开第二个实例，会把已有窗口叫出来 |

> 想要开机就待在托盘里，把 exe 的快捷方式丢进 `shell:startup` 即可。

## 授权（按天）

发给别人之前先按天授权。首次启动自动给 **1 天试用**；到期后「开始测试 / 自动循环 / 重启 WorkBuddy」会被锁住，界面弹激活窗口。

流程：用户在激活窗口复制**本机机器码** → 你在自己机器上签发 → 把授权码（`WBL1.…`）或 `.lic` 文件发回去 → 对方粘贴或点「选择授权文件…」。

**独立 exe（推荐，免安装）**：`src-tauri\target\release\license-maker.exe`（约 6.6 MB），拷到哪都能双击用，不用安装、不用装 .NET。
和主程序可以同时开着（用独立的 WebView2 数据目录），只读本机私钥，exe 里没有私钥。构建：

    pnpm dev:maker      # 调试运行（内嵌当前界面，不热更新；改了界面重跑一次即可）
    pnpm build:maker    # 产出免安装单文件 exe（打包前先关掉正在运行的生成器）

**WinForms 备用版（不想编译时用）**：双击 `tools\授权生成器.vbs`（或 `tools\授权生成器.cmd`），
填机器码 / 姓名 / 天数 / 套餐 →「生成并保存…」，结果区能直接复制授权码；「发码环境」里看私钥状态、打开台账 CSV；
找不到 `license-gen.exe` 时点「构建发码工具」一键编译。

命令行版（脚本/批量时用），`tauri build` 不会编译它，也打不进安装包：

    cd src-tauri
    cargo build --features issuer --bin license-gen
    .\target\debug\license-gen.exe keygen                                  # 只做一次
    .\target\debug\license-gen.exe status                                  # 私钥 / 台账 / 本机机器码
    .\target\debug\license-gen.exe machine                                 # 自测：本机机器码
    .\target\debug\license-gen.exe new --machine K3M9-7QXA-2BVT-8NHD --name 张三 --days 90 --out 张三.lic
    .\target\debug\license-gen.exe check --file .\张三.lic
    .\target\debug\license-gen.exe list                                    # 发放台账 issued.csv

- **有效期叠加**：续期码和旧码都留着，生效日期取最晚的那个，提前续期不会吃掉剩余天数
- **换机限制**：授权绑定机器码；换电脑 / 重装系统后机器码会变，需要重新签发
- **防改时间**：到期时间在签名里，本地改不了；授权过期后把系统时间往回调会被里程表识别并锁授权（只是校正误调的时间不会被误锁）
- 便携版：把 `wb-expert-lab.lic` 放在 exe 同目录会自动导入；测试时可用 `WB_LICENSE_PATH` 把授权状态指到临时文件
- 私钥在 `%USERPROFILE%\.wb-license\issuer.key`，**丢了等于所有已发授权作废**，请单独备份；不要提交仓库、不要发给别人

## 常见问题

**提示「自动化通道未开启」**
WorkBuddy 不是用调试端口启动的。点应用里的「重启 WorkBuddy」，或双击 启动WorkBuddy-自动化版.cmd。

**换了调试端口，点重启后连不上？**
不用先手动关 WorkBuddy：改好端口直接点「重启 WorkBuddy」，它会先结束正在运行的 WorkBuddy（等进程真正退出）再按新端口启动。如果提示关不掉，通常是 WorkBuddy 以管理员权限启动的，手动关一次再点重启即可。

**提示「没找到 WorkBuddy」**
路径没有写死。应用按这个顺序找，取第一个真实存在的：

1. `config.json` 里的 `workbuddyExe`（默认是空，表示交给后面几级）
2. 注册表 `workbuddy://` 协议登记的打开方式
3. 注册表 `App Paths\WorkBuddy.exe`
4. 常见目录：`Program Files`、`Program Files (x86)`、`%LOCALAPPDATA%\Programs`
5. 正在运行的 WorkBuddy 进程路径

所以装在别处、配置里路径写错都能兜底。真找不到时，提示条里点「浏览…」手动选一次 `WorkBuddy.exe`，选完会写回配置。

**改完专家后测的还是旧版本？**
本工具测的是「市场里那一位专家」——详情页显示的那一版。刚改完还没发布 / 市场没更新，召唤到的仍是旧版本。

**应用打不开 / 一闪就退**
看 `%APPDATA%\cn.wbtest.expertlab\app.log` 里的 `[panic]` / `[fatal]`。

**提示「WorkBuddy 的模型列表里没有「XXX」」**
WorkBuddy 那边上架/下架或改名了。点「读取模型」刷新一遍再选；这条提示里也会列出当前可选的全部模型。

**模型下拉是空的**
还没从 WorkBuddy 读过：连上自动化通道（顶部端口通着）后点一次「读取模型」。

**WorkBuddy 一闪就退**
启动它时如果带着 `ELECTRON_RUN_AS_NODE=1`，Electron 会退化成 node 直接退出。本应用启动它时会主动清掉这个变量。
