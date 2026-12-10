# 授权有效期（按天授权）方案

> 目标：这个测试台发给别人用之前，能按「N 天」发放授权；到期自动锁死自动化功能，
> 换一台电脑不能用同一份授权，续期只需要你发一个新授权文件。
>
> **状态：方案 A 已实现（v0.8.0）。** 实际代码见 `src-tauri/src/license.rs`、`src-tauri/src/bin/license_gen.rs`；
> 下面的设计说明与取舍仍然有效，服务器授权（方案 C）按第 7 节预留的扩展点继续加。
>
> 本文其余部分保留为设计记录。

---

## 1. 先回答「能不能做」

能，而且这个项目改起来不大。原因：

- 真正值钱的能力只有 3 个入口：`run_test`（手动跑一批）、`set_loop`（开自动循环）、
  `auto_loop::trigger`（循环到点自己跑），再加一个 `restart_workbuddy`（重启 WorkBuddy 带自动化通道）。
  把授权检查放在 Rust 的这几处，前端怎么点都绕不过去。
- 界面已经有轮询（`useAppState` 1.2s / 4s 一次 `get_state`），授权剩余天数可以顺带返回、自动刷新，
  不用新增推送机制。
- `store.rs` 已经有现成的 JSON 落盘写法，授权文件的读写直接复用。

但要说清楚一件事：**客户端本地校验只能提高门槛，做不到绝对防破解。** 决定方案前先想清楚风险到底是哪种：

| 你担心的 | 天数授权能解决吗 | 更该用的手段 |
| --- | --- | --- |
| 别人拷走 exe，在自己电脑长期用 | ✅ 机器码绑定 + 到期 | 本方案 A |
| 别人拿着你的安装包到处发 | ✅ 一般规模够用 | A，或在线激活 |
| 别人拿去猛跑，烧 WorkBuddy 额度/账号 | ⚠️ 只能限制「用多久」，管不了「用多少」 | 授权天数 + **每日轮次上限** |
| 有人专门逆向你的程序 | ❌ 本地方案挡不住 | 在线激活 + 短租约（方案 C） |

如果风险主要是第三种（怕别人乱跑），建议 **天数授权 + 每日轮次上限** 一起做，后者更便宜也更直接。

---

## 2. 三种方案对比

| | 方案 0：编译期写死到期日 | **方案 A：离线签名授权（推荐）** | 方案 C：在线激活 + 租约 |
| --- | --- | --- | --- |
| 做法 | 打包时把到期时间编进程序 | 你用私钥签发 `N 天` 的授权文件，程序用内置公钥验签 | 程序向你的服务器激活，服务器发 7 天短租约 |
| 给不同人发不同期限 | ❌ 每人打一个包 | ✅ 一个包，发不同授权文件 | ✅ |
| 换机限制 | ❌ | ✅ 机器码绑定 | ✅ |
| 到期续期 | 重新打包 | ✅ 发新文件，即时生效 | ✅ 自动续 |
| 远程吊销 | ❌ | ❌（只能不再续期） | ✅ |
| 防时间回拨 | ❌ | ✅（里程表） | ✅（服务器时间） |
| 需要服务器 | 无 | 无 | 要（HTTPS + 一个接口） |
| 开发量 | 0.5 小时 | **2～3 人天** | A + 2～3 人天 |
| 适合 | 一次性试用包 | 内部/小范围发同事 | 对外售卖、按订阅收费 |

**建议：先做方案 A。** 它不改部署方式、不需要服务器，80% 的「发给别人有风险」问题就解决了。
将来真要对外卖，再在 A 的存储结构上加在线租约即可（A 的状态设计已经给 C 留了位置）。

---

## 3. 方案 A 详设

### 3.1 总体流程

```text
你的机器（离线，私钥只在本地）                 同事的机器（内置公钥）
┌──────────────────────────┐                ┌───────────────────────────────┐
│ license-gen new          │   授权文件     │ 测试台启动                     │
│  --machine ABCD-…        │  ───────────▶  │ 读 license + 验签 + 校验机器码 │
│  --days 30 --name 张三   │  .lic 文件     │ 通过 → 正常用                  │
└──────────────────────────┘                │ 过期/无 → 弹激活窗口，锁住自动化 │
                                            └───────────────────────────────┘
```

- 同事第一次打开 → 激活窗口显示 **本机机器码**（例如 `K3M9-7QXA-2BVT-8NHD`）+「复制」按钮
- 他把机器码发给你 → 你用 `license-gen` 生成 `张三-90天.lic` 发回去
- 他在激活窗口点「导入授权文件」→ 立即生效，界面顶部显示「授权剩余 90 天」

### 3.2 授权文件格式（`.lic`）

```json
{
  "version": 1,
  "payload": "eyJ2IjoxLCJtaWQiOiJLM005LTdRWEEtMkJWVC04TkhEIiwibmFtZSI6IuW8oOS4iSIsInBsYW4iOiJwcm8iLCJpYXQiOjE3OTAwMDAwMDAsImV4cCI6MTc5MjU5MjAwMH0",
  "sig": "MEUCIQ…（base64，Ed25519 64 字节签名）",
  "display": "张三 · pro · 2026-12-10 ~ 2027-01-09"
}
```

关键点：

- **`payload` 存的是 base64 后的原始字节**，签名就是对这段字节签的，
  程序验签后再解析 JSON。这样永远不存在「序列化顺序不一致导致验签失败」的坑。
- payload 内容（人类可读，方便你排查）：

  ```json
  { "v": 1, "mid": "K3M9-7QXA-2BVT-8NHD", "name": "张三", "plan": "pro",
    "iat": 1790000000, "exp": 1792592000 }
  ```

  `iat`/`exp` 是 **Unix 秒（UTC）**，`exp = iat + days×86400`。
  `mid` 为 `"*"` 表示不绑机器（不推荐）。
- `display` 只是给人看的，程序不采信，实际以验签后的 payload 为准。
- 默认文件名 `姓名-机器码-生成时间-天数.lic`，例如
  `张三-VHA9-M9KP-4TE2-FCMC-20261210-1347-90天.lic`，方便你自己归档。

**签名算法：Ed25519**（`ed25519-dalek`）。选它的理由：纯 Rust、无系统依赖、签名字节短（64B）、
公钥可以放心写进程序——就算被逆出来也签不出新授权。**千万别用 HMAC/对称密钥**，
那等于把私钥塞进 exe，谁都能造授权。

### 3.3 机器码怎么算

```rust
// src-tauri/src/license.rs
// Windows：HKLM\SOFTWARE\Microsoft\Cryptography 下的 MachineGuid（winreg 已是依赖）
//          + CPU 型号（sysinfo 已是依赖）
// 非 Windows：hostname + 一个首次运行生成并落盘的随机 id
// sha256 后取前 10 字节 → Crockford Base32（去掉 I/L/O/U）→ 16 位，4 位一组
fn machine_code() -> String  // 例：K3M9-7QXA-2BVT-8NHD
```

- 选 MachineGuid 而不是硬盘序列号：重装系统会变（合理，需要重新发码），但换硬盘/加硬盘不会变。
- 不做「主板 UUID + 网卡 MAC 多因子」，因为网卡会变、虚拟机克隆会让一堆人撞码；
  1 个 MachineGuid 对几十人的发放量足够。
- 机器码只在**激活时**需要发给对方，不涉及隐私。

### 3.4 本地存储与防时间回拨

存到 `%APPDATA%\cn.wbtest.expertlab\license.json`：

```json
{
  "codes":   ["<授权文件原文，可能多条：续期码叠加>"],
  "maxSeen": 1790123456,
  "firstRun": 1789000000
}
```

规则：

1. **验签、有效期以签名 payload 为准**，本地只缓存，不存「剩余天数」这种可被改的数字。
2. **续期不丢天数**：保留所有历史授权码，有效期取「所有验签通过且机器码匹配的码」里 `exp` 的最大值。
   这样对方提前 10 天续期也不会把原来的 10 天吃掉。
3. **时间回拨检测（里程表）**：每次启动 / 每次轮询都执行
   `maxSeen = max(maxSeen, now)` 并落盘；如果 `now + 10 分钟 < maxSeen`，
   **并且回拨会让一份已经过期的授权重新生效**（`maxSeen >= exp > now`），
   才判定为「系统时间被回拨」并锁授权。
   只是把误调快的时钟改回来（授权仍然有效）不会被误锁。
   `maxSeen` 同时镜像写一份到注册表 `HKCU\Software\cn.wbtest.expertlab`，
   只删 `license.json` 抹不掉回拨记录。
4. **首次安装自动试用**（可选，建议做）：`firstRun` 不存在时自动给 1 天试用，
   避免发版当天全员锁死、你被消息淹没。注意这只防君子——清 `%APPDATA%` 就能再试，
   内部使用可接受。
5. 便携版：除了 `%APPDATA%`，再找 exe 同目录的 `wb-expert-lab.lic`，找到就自动导入。

### 3.5 授权状态机（返回给前端）

```rust
// models.rs
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LicenseStatus {
    pub state: String,       // ok / trial / expiring / expired / invalid / missing / clock_error
    pub days_left: i64,      // 剩余天数（向上取整，过期或无效为 0）
    pub expires_at: i64,     // Unix 秒
    pub machine_code: String,
    pub holder: String,      // 授权给谁
    pub plan: String,
    pub message: String,     // 直接展示给用户的文案
}
```

放进 `AppStateSnapshot`（`models.rs` 与 `src/api/types.ts` 两边同步加字段）。
`state` 的判定顺序：

```text
clock_error（时间被回拨） > invalid（签名/机器码不符） > expired（now >= exp）
> trial（试用中） > expiring（剩余 <= 7 天） > ok
```

### 3.6 在哪几个地方拦

后端（**唯一可信的拦截点**）：

| 文件 | 位置 | 动作 |
| --- | --- | --- |
| `commands.rs` | `run_test` 开头 | 未授权 → `CmdError::new("LICENSE_REQUIRED", "授权已过期…")` |
| `commands.rs` | `set_loop`，`input.enabled == true` 时 | 同上（关闭循环永远允许） |
| `commands.rs` | `restart_workbuddy` | 同上（重启本质是在为自动化服务） |
| `auto_loop.rs` | `trigger()` 第一步 | 过期则 `enabled = false` + 写 note「授权已过期，自动循环停止」 |
| `lib.rs` | `setup` 里 spawn 一个 60s 定时器 | 过期时停循环、`abort` 当前批次（或让当前批次跑完，见下） |

**过期瞬间正在跑的那一批怎么处理**：建议「让当前批次跑完，不再启动新批次」。
理由：跑到一半中断会留下半截记录，用户体感很差；一轮测试最多也就几分钟。
实现上 `run_test` 只在**开始**时检查，`trigger` 和定时器负责阻止新批次。

前端（只是 UX，不是防线）：

- `AppStateSnapshot.license` → `useAppState` 暴露 `license`。
- `App.vue`：`state === 'expired' | 'missing' | 'invalid' | 'clock_error'` 时弹**遮罩式激活对话框**
  （机器码 + 复制 + 导入 `.lic` + 「联系作者」文案），并禁用「开始测试」「开启循环」。
- `state === 'expiring'`：顶部黄条「授权剩余 5 天，请及时续期」，可关闭。
- `TopBar` 右侧显示小徽标：`授权 90 天` / `授权即将到期` / `未授权`，点击打开授权信息。
- 托盘 tooltip 同步一句（`lib.rs` 的 `sync_tray`）：过期时显示「授权已过期」。

### 3.7 发码工具（只在你机器上跑，不进安装包）

新增一个独立 bin：`src-tauri/src/bin/license-gen.rs`，并在 `Cargo.toml` 里加
`required-features = ["issuer"]`，默认 `tauri build` 不会编译它，也不可能被 NSIS 打进安装包：

```toml
[features]
issuer = ["dep:getrandom"]

[[bin]]
name = "license-gen"
path = "src/bin/license-gen.rs"
required-features = ["issuer"]
```

```text
license-gen keygen                      # 生成私钥 → %USERPROFILE%\.wb-license\issuer.key（只做一次）
license-gen machine                     # 打印本机机器码（自测用）
license-gen new --machine K3M9-7QXA-2BVT-8NHD --name 张三 --days 90 --plan pro --out 张三.lic
license-gen check --file 张三.lic        # 自己先验一遍
license-gen status                      # 私钥 / 台账 / 本机机器码
license-gen list                        # 可选：读本地发放台账

> 已实现图形版：仓库里 `tools\授权生成器.vbs`（WinForms 小窗口，底层调用同一个 license-gen）。
> 填机器码 / 姓名 / 天数 / 套餐 → 生成并保存 `.lic`，可复制授权码、查看台账。
```

- 私钥**绝不进仓库**：`.gitignore` 加 `.wb-license/`、`*.key`。
- 生成时把「机器码、姓名、天数、签发时间、文件名」追加到 `.wb-license/issued.csv`，
  以后续期/排查一目了然。
- 想更稳：私钥单独放 U 盘/密码管理器，用时导入环境变量 `WB_ISSUER_KEY`。

### 3.8 代码骨架（示意，不是最终实现）

```rust
// src-tauri/src/license.rs
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

/// 构建时写死的公钥（32 字节）。私钥只在发码工具里。
const PUBKEY_B64: &str = "…";
const CLOCK_SKEW_SECS: i64 = 600;
const EXPIRING_DAYS: i64 = 7;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Payload {
    pub v: u8,
    pub mid: String,   // "*" = 不绑机
    pub name: String,
    pub plan: String,
    pub iat: i64,
    pub exp: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LicenseFile {
    pub version: u8,
    pub payload: String, // base64(UTF-8 JSON)
    pub sig: String,     // base64(64B)
    #[serde(default)]
    pub display: String,
}

/// 验签 + 解析。失败一律 fail-closed。
pub fn parse(code: &str) -> Result<Payload, CmdError> {
    let file: LicenseFile = serde_json::from_str(code)
        .map_err(|_| CmdError::new("LICENSE_INVALID", "授权文件格式不对"))?;
    let raw = B64.decode(&file.payload)
        .map_err(|_| CmdError::new("LICENSE_INVALID", "授权内容损坏"))?;
    let sig_bytes = B64.decode(&file.sig)
        .map_err(|_| CmdError::new("LICENSE_INVALID", "签名损坏"))?;
    let key_bytes = B64.decode(PUBKEY_B64).map_err(|_| CmdError::internal("内置公钥损坏"))?;
    let key = VerifyingKey::from_bytes(&key_bytes.try_into().map_err(|_| CmdError::internal("公钥长度不对"))?)
        .map_err(|_| CmdError::internal("公钥无效"))?;
    let sig = Signature::from_slice(&sig_bytes)
        .map_err(|_| CmdError::new("LICENSE_INVALID", "签名长度不对"))?;
    key.verify(&raw, &sig)
        .map_err(|_| CmdError::new("LICENSE_INVALID", "签名校验失败（文件被改过）"))?;
    serde_json::from_slice(&raw)
        .map_err(|_| CmdError::new("LICENSE_INVALID", "授权内容无法解析"))
}
```

```rust
// commands.rs 新增
#[tauri::command]
pub async fn license_status(state: State<'_, AppState>) -> Result<LicenseStatus, CmdError> { … }

#[tauri::command]
pub async fn activate_license(state: State<'_, AppState>, code: String) -> Result<LicenseStatus, CmdError> {
    // 验签 → 校验 mid == machine_code() → 写 license.json → 返回新状态
}

#[tauri::command]
pub async fn pick_license_file(state: State<'_, AppState>) -> Result<LicenseStatus, CmdError> {
    // rfd 选 .lic（rfd 已是依赖），读文件后走同一套激活逻辑
}
```

前端三点改动：`src/api/types.ts` 加 `LicenseStatus` 与 `license` 字段；`client.ts` 加三个方法；
新增 `components/LicenseDialog.vue` + `components/LicenseBanner.vue`。

### 3.9 防绕过要点（别踩的坑）

1. **检查只在 Rust 做**，前端按钮置灰只是体验，不是安全。
2. **fail-closed**：读不到授权、解析失败、验签失败、机器码不符，全部当「未授权」，不能「出错就放行」。
3. **debug 构建放行**：`#[cfg(debug_assertions)] fn ensure(...) { Ok(...) }`，
   方便你本地开发；发布用 release，天然不含这段。
4. **不要内置万能码**，也不要内置私钥/对称密钥。
5. 授权文件本身不加密也没关系（内容公开、签名防伪）；**但不要在里面放手机号等敏感信息**。
6. 版本升级后授权要能继续用：机器码算法和 payload 里 `v` 字段一升级就固定下来，别改；
   要扩展字段用可选字段 + `#[serde(default)]`。

---

## 4. 改哪些文件（清单）

| 文件 | 改动 |
| --- | --- |
| `src-tauri/Cargo.toml` | 加 `ed25519-dalek`、`sha2`（base64 已有）、可选 `getrandom`；加 `issuer` feature 与 `[[bin]] license-gen` |
| `src-tauri/src/license.rs` | 新增：机器码、验签、状态机、存储、时间回拨、单测 |
| `src-tauri/src/lib.rs` | `mod license;`；`setup` 里初始化 + spawn 60s 定时器；注册 3 个新命令；`sync_tray` 显示授权状态 |
| `src-tauri/src/models.rs` | 加 `LicenseStatus`；`AppStateSnapshot` 加 `license` 字段 |
| `src-tauri/src/state.rs` | `AppState` 加 `license: Mutex<LicenseInner>` 与路径 |
| `src-tauri/src/commands.rs` | `get_state` 带上授权；`run_test` / `set_loop` / `restart_workbuddy` 开头调 `license::ensure` |
| `src-tauri/src/auto_loop.rs` | `trigger` 第一步检查授权，过期就停循环 |
| `src-tauri/src/bin/license-gen.rs` | 新增：keygen / new / check / list |
| `src/api/types.ts`、`src/api/client.ts` | 授权字段与三个 API |
| `src/composables/useAppState.ts` | 暴露 `license` + `activateLicense` / `pickLicenseFile` |
| `src/App.vue` | 授权遮罩、到期黄条、过期时禁用入口 |
| `src/components/LicenseDialog.vue`、`LicenseBanner.vue` | 新增 UI |
| `.gitignore` | `.wb-license/`、`*.key`、`*.lic`（如果你不想把发包留档在仓库） |
| `README.md`、`CHANGELOG.md` | 授权说明 + 版本 0.7.0 |

---

## 5. 工作量与节奏

| 步骤 | 内容 | 预估 |
| --- | --- | --- |
| 1 | `license.rs`（机器码/验签/状态机/回拨/存储）+ 单测 | 1 人天 |
| 2 | `license-gen` 发码工具 + 私钥管理 + 台账 | 0.5 人天 |
| 3 | 命令层接入 + 自动循环拦截 + 定时器 | 0.5 人天 |
| 4 | 前端对话框/黄条/徽标/类型 | 0.5～1 人天 |
| 5 | 联调、打包、发码演练、文档 | 0.5 人天 |
| | **合计** | **2～3 人天** |

建议按以下顺序上线：

1. 先只做后端（第 1～3 步），用 `cargo test` + 手工授权文件验证；此时前端看不到变化，risk 最低。
2. 再加前端，版本号升到 `0.7.0`，`pnpm build` 出包。
3. **发版前先给现有几位同事各发一个 90 天码**（或者开启 1 天自动试用），避免一升级全员锁死。

---

## 6. 测试清单

- [ ] 全新安装、没有任何授权 → 遮罩出现，机器码正确，「开始测试」不可用
- [ ] 导入有效 `.lic` → 立即解锁，剩余天数 = `ceil((exp-now)/86400)`
- [ ] 同一个人续期：导入新码后有效期为两者 `exp` 的较大值，不会缩短
- [ ] 把 `.lic` 里 `exp` 改大 → 显示「签名校验失败」
- [ ] 把 `.lic` 拿到另一台机器导入 → 显示「授权与本机不匹配」并展示机器码
- [ ] 系统时间调到过期之后 → 锁定；自动循环自动停止；已跑批次允许跑完
- [ ] 授权过期后把系统时间往回拨 → `clock_error`，提示校正时间（并说明不是「授权失效」）
- [ ] 授权仍有效时，把误调快的时钟改回来 → 不误报 `clock_error`，按当前时间正常判定
- [ ] 删除 `license.json` 后重启 → 回到未授权（不会延长有效期）
- [ ] 删除 `license.json` + 回拨时间 → 注册表里程表仍能拦住
- [ ] 开着自动循环时授权到期 → 本轮跑完后不再排下一轮，托盘提示更新
- [ ] 便携版：exe 同目录放 `*.lic` 自动导入
- [ ] release 构建里没有 `license-gen.exe`（NSIS 只打主程序，仍建议检查一遍）
- [ ] debug 构建可以直接用（本地开发无感）

---

## 7. 如果以后要「防到底」：方案 C 在线激活（简版）

在 A 的基础上加一个接口即可，代码改动集中在 `license.rs` 的「取授权」环节：

```text
POST https://你的域名/api/activate
  { machineId, code(可选), version }
→ { payload, sig }         // 服务器签发，比如 7 天有效期
```

- 程序启动时先验本地租约；剩余 < 2 天或联网失败时静默续租；续租失败进入 3 天宽限期。
- 服务器能做的事：按机器码封禁、强制下线、统计谁在用、按时长计费。
- 成本：一台小服务器 + 域名 + HTTPS（或 Cloudflare Worker / Serverless 函数即可），
  再加 2～3 人天。好处是**时间以服务器为准**，本地改时间完全无效。
- 注意：租约过期不能把用户正在跑的批次直接掐掉，同样采用「跑完当前批次再锁」。

---

## 8. 运营层面的建议

- **一个码只能绑一台机器**；对方换电脑，你重新发一个（旧码不用管，自然到期）。
- **发码台账**：`issued.csv` 记 `机器码, 姓名, 天数, 签发日, 截止日, 文件名`，
  到期前一周主动问一句要不要续。
- **期限策略**：内部同事建议 90 天；试用/外部 7～30 天；不给长期码，避免「发了就收不回」。
- **撤销**：离线方案没有远程撤销，只能「不再续期 + 提醒」；真需要立即封停，只能上方案 C。
- **免责/告知**：授权文件里写清「仅限本人本机使用」，在 README 里加一段「授权说明」。
- **不要承诺「绝对防盗版」**：本地校验只能提高门槛，说清楚边界，避免以后扯皮。

---

## 9. 明确不做的

- 不做硬件指纹多因子（网卡/主板/硬盘全绑）：换网卡就锁死，维护成本远大于收益。
- 不做代码混淆 / 反调试：投入产出比低，真要防逆向就直接上在线租约。
- 不做「试用到期自动删除数据」：太激进，容易误伤，仅锁定功能即可。
- 不把授权逻辑放到前端：Vue 代码全在 exe 里，改了也没用，只会增加维护负担。
