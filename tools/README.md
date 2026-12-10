# 授权生成器（作者本机用）

两种形态，功能一致，私钥都在 `%USERPROFILE%\.wb-license\issuer.key`：

## 1. 独立 exe（推荐）

构建（在仓库根目录）：

    pnpm dev:maker      # 调试运行
    pnpm build:maker    # 产出免安装 exe（会先检查生成器是否开着）

产物：`src-tauri\target\release\license-maker.exe`（约 6.6 MB）。免安装，拷走就能双击；
和主程序同时开着也没问题（独立 WebView2 数据目录）。exe 里没有私钥，只读本机私钥文件。

界面：填机器码 / 姓名 / 天数 / 套餐 →「生成授权」→ 可复制授权码或「保存 .lic…」；
「打开台账」「查看台账」看发放记录；私钥不存在时页面底部出现「生成私钥…」。

## 2. WinForms 备用版（不想编译时用）

双击 `授权生成器.vbs`（不闪控制台）或 `授权生成器.cmd`。
底层调用 `src-tauri\target\{release,debug}\license-gen.exe`（`--features issuer` 构建才有），
找不到时会显示「构建发码工具」按钮。

## 安全

私钥：**丢了所有授权作废，泄露了别人能自己造授权**。这个工具只留在作者本机，不要发给别人，也不随安装包发布。
