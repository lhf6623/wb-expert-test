# 授权生成器（作者本机工具）：WinForms 外壳，调用 license-gen.exe。
# 不随安装包发布，也不影响主程序；私钥始终只在本机。
param([switch]$SelfTest)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
# 原生 exe 的输出按 UTF-8 解码，否则出错提示里的中文会变成乱码
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }
Add-Type -AssemblyName System.Drawing

try { [System.Windows.Forms.Application]::SetHighDpiMode('SystemAware') } catch { }

$script:ToolsDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$script:RepoRoot = Split-Path -Parent $script:ToolsDir
$script:Manifest = Join-Path $script:RepoRoot 'src-tauri\Cargo.toml'
$script:Exe = $null
$script:Wire = ''
$script:Status = $null

function Find-LicenseExe {
    $candidates = @(
        (Join-Path $script:ToolsDir 'license-gen.exe'),
        (Join-Path $script:RepoRoot 'src-tauri\target\release\license-gen.exe'),
        (Join-Path $script:RepoRoot 'src-tauri\target\debug\license-gen.exe')
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) { return $candidate }
    }
    return $null
}

function Run-Exe {
    param([string[]]$Arguments)
    if (-not $script:Exe) { throw '找不到 license-gen.exe' }
    $output = & $script:Exe @Arguments 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { throw ($output.Trim()) }
    return $output
}

function Show-Error {
    param([string]$Message)
    [void][System.Windows.Forms.MessageBox]::Show($Message, '授权生成器', 'OK', 'Warning')
}

function Show-Info {
    param([string]$Message)
    [void][System.Windows.Forms.MessageBox]::Show($Message, '授权生成器', 'OK', 'Information')
}

function New-Label {
    param($Parent, [string]$Text, [int]$X, [int]$Y, [int]$Width = 80, [int]$Height = 20)
    $label = New-Object System.Windows.Forms.Label
    $label.Text = $Text
    $label.Location = New-Object System.Drawing.Point($X, $Y)
    $label.Size = New-Object System.Drawing.Size($Width, $Height)
    $label.AutoSize = $false
    $Parent.Controls.Add($label)
    return $label
}

function New-Group {
    param($Parent, [string]$Text, [int]$X, [int]$Y, [int]$Width, [int]$Height)
    $group = New-Object System.Windows.Forms.GroupBox
    $group.Text = $Text
    $group.Location = New-Object System.Drawing.Point($X, $Y)
    $group.Size = New-Object System.Drawing.Size($Width, $Height)
    $Parent.Controls.Add($group)
    return $group
}

function Refresh-Status {
    $script:Exe = Find-LicenseExe
    if (-not $script:Exe) {
        $script:lblKey.Text = '未找到 license-gen.exe。先点「构建发码工具」（需要 Rust 工具链）。'
        $script:btnGenerate.Enabled = $false
        $script:btnKeygen.Enabled = $false
        $script:btnBuild.Visible = $true
        $script:statusLabel.Text = '等待构建发码工具'
        return
    }

    $script:btnBuild.Visible = $false
    try {
        $jsonPath = Join-Path $env:TEMP ('wb-lic-status-' + [guid]::NewGuid().ToString('N') + '.json')
        Run-Exe -Arguments @('status', '--json-out', $jsonPath) | Out-Null
        $script:Status = (Get-Content -LiteralPath $jsonPath -Raw -Encoding UTF8) | ConvertFrom-Json
        Remove-Item -LiteralPath $jsonPath -Force -ErrorAction SilentlyContinue
    } catch {
        $script:lblKey.Text = '读取发码状态失败：' + $_.Exception.Message
        $script:statusLabel.Text = '读取发码状态失败'
        return
    }

    $keyState = '未生成'
    if ($script:Status.keyExists) { $keyState = '已存在' }
    $lines = @(
        ('私钥：' + $script:Status.keyPath + '（' + $keyState + '）'),
        ('台账：' + $script:Status.ledgerPath),
        ('本机机器码：' + $script:Status.machine)
    )
    if ($script:Status.keyExists) {
        $lines += '提示：私钥丢了所有已发授权都会作废，请单独备份（密码管理器 / U 盘）。'
    }
    $script:lblKey.Text = ($lines -join [Environment]::NewLine)
    $script:btnKeygen.Enabled = -not $script:Status.keyExists
    $script:btnGenerate.Enabled = $script:Status.keyExists
    if (-not $script:txtMachine.Text) {
        $script:txtMachine.Text = [string]$script:Status.machine
    }
    $script:statusLabel.Text = '就绪'
}

function Generate-License {
    if (-not $script:Exe) {
        Show-Error '找不到 license-gen.exe，先点「构建发码工具」。'
        return
    }
    if (-not $script:Status -or -not $script:Status.keyExists) {
        Show-Error '还没有私钥。先点「生成私钥…」并备份好，再签发授权。'
        return
    }

    $machine = $script:txtMachine.Text.Trim()
    if (-not $machine) {
        Show-Error '先填入对方的机器码（从激活窗口复制），或点「填入本机」。'
        return
    }
    $clean = ($machine -replace '[^0-9A-Za-z]', '').ToUpper()
    if ($clean.Length -ne 16 -and $machine -ne '*') {
        Show-Error ('机器码应为 16 位（形如 K3M9-7QXA-2BVT-8NHD），当前是：' + $machine)
        return
    }

    $name = $script:txtName.Text.Trim()
    $days = [int]$script:numDays.Value
    $plan = $script:txtPlan.Text.Trim()
    if (-not $plan) { $plan = 'pro' }

    $who = '未署名'
    if ($name) { $who = $name }
    $fileStem = ($who -replace '[\\/:*?"<>| ]', '_')
    $machinePart = 'ANY'
    if ($machine -ne '*') { $machinePart = ($clean -replace '(.{4})(?=.)', '$1-') }
    $stamp = (Get-Date).ToString('yyyyMMdd-HHmm')
    $defaultName = $fileStem + '-' + $machinePart + '-' + $stamp + '-' + [string]$days + '天.lic'

    $dialog = New-Object System.Windows.Forms.SaveFileDialog
    $dialog.Title = '保存授权文件'
    $dialog.Filter = '授权文件 (*.lic)|*.lic|所有文件 (*.*)|*.*'
    $dialog.FileName = $defaultName
    if ($script:Status.keyPath) {
        $dialog.InitialDirectory = Split-Path -Parent $script:Status.keyPath
    }
    if ($dialog.ShowDialog() -ne [System.Windows.Forms.DialogResult]::OK) { return }

    try {
        $jsonPath = Join-Path $env:TEMP ('wb-lic-issue-' + [guid]::NewGuid().ToString('N') + '.json')
        Run-Exe -Arguments @(
            'new',
            '--machine', $machine,
            '--days', [string]$days,
            '--name', $name,
            '--plan', $plan,
            '--out', $dialog.FileName,
            '--json-out', $jsonPath
        ) | Out-Null
        $data = (Get-Content -LiteralPath $jsonPath -Raw -Encoding UTF8) | ConvertFrom-Json
        Remove-Item -LiteralPath $jsonPath -Force -ErrorAction SilentlyContinue
    } catch {
        Show-Error ('生成失败：' + [Environment]::NewLine + $_.Exception.Message)
        return
    }

    $script:Wire = [string]$data.wire
    $iatText = [System.DateTimeOffset]::FromUnixTimeSeconds([long]$data.iat).LocalDateTime.ToString('yyyy-MM-dd')
    $displayName = '（未署名）'
    if ($data.name) { $displayName = [string]$data.name }
    $lines = @(
        '授权已生成',
        '',
        ('文件：' + $data.file),
        ('机器码：' + $data.machine),
        ('授权给：' + $displayName),
        ('有效期：' + $iatText + ' ~ ' + $data.expires + '（' + $data.days + ' 天）'),
        '',
        '授权码（也可以直接粘贴给对方）：',
        $script:Wire
    )
    $script:txtResult.Text = ($lines -join [Environment]::NewLine)
    $script:btnCopy.Enabled = $true
    $script:statusLabel.Text = '已保存：' + $data.file
}

function Copy-Wire {
    if (-not $script:Wire) {
        Show-Error '还没有生成授权码。'
        return
    }
    [System.Windows.Forms.Clipboard]::SetText($script:Wire)
    $script:statusLabel.Text = '授权码已复制到剪贴板'
}

function New-Key {
    $target = '默认目录'
    if ($script:Status) { $target = $script:Status.keyPath }
    $question = @(
        ('将生成一把新的发码私钥：' + $target),
        '',
        '请生成后立刻备份（密码管理器 / U 盘）。',
        '私钥丢了，所有已发授权都会作废；私钥泄露，别人就能自己造授权。',
        '',
        '继续吗？'
    ) -join [Environment]::NewLine
    $answer = [System.Windows.Forms.MessageBox]::Show($question, '生成私钥', 'YesNo', 'Warning')
    if ($answer -ne 'Yes') { return }

    try {
        Run-Exe -Arguments @('keygen') | Out-Null
        Refresh-Status
        Show-Info ('私钥已生成：' + [Environment]::NewLine + $script:Status.keyPath + [Environment]::NewLine + [Environment]::NewLine + '记得备份。')
    } catch {
        Show-Error ('生成私钥失败：' + [Environment]::NewLine + $_.Exception.Message)
    }
}

function Open-Ledger {
    if ($script:Status -and (Test-Path -LiteralPath $script:Status.ledgerPath)) {
        Invoke-Item -LiteralPath $script:Status.ledgerPath
    } else {
        Show-Info '还没有发放记录：签发第一张授权后会自动生成台账。'
    }
}

function Fill-LocalMachine {
    if (-not $script:Exe) { return }
    try {
        $script:txtMachine.Text = (Run-Exe -Arguments @('machine')).Trim()
        $script:statusLabel.Text = '已填入本机机器码'
    } catch {
        Show-Error ('读取本机机器码失败：' + $_.Exception.Message)
    }
}

function Build-Tool {
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo) {
        Show-Error '没找到 cargo。请先安装 Rust 工具链（rustup）。'
        return
    }
    if (-not (Test-Path -LiteralPath $script:Manifest)) {
        Show-Error ('找不到 ' + $script:Manifest + '。请把 tools 目录放在仓库根目录下。')
        return
    }

    $script:btnBuild.Enabled = $false
    $script:statusLabel.Text = '正在构建 license-gen.exe（首次约 1 分钟）…'
    [System.Windows.Forms.Application]::DoEvents()
    $previousCursor = [System.Windows.Forms.Cursor]::Current
    [System.Windows.Forms.Cursor]::Current = [System.Windows.Forms.Cursors]::WaitCursor
    try {
        $output = & cargo build --manifest-path $script:Manifest --features issuer --bin license-gen 2>&1 | Out-String
        if ($LASTEXITCODE -ne 0) { throw $output.Trim() }
        Refresh-Status
        $script:statusLabel.Text = '发码工具已就绪'
    } catch {
        Show-Error ('构建失败：' + [Environment]::NewLine + $_.Exception.Message)
        $script:statusLabel.Text = '构建失败'
    } finally {
        [System.Windows.Forms.Cursor]::Current = $previousCursor
        $script:btnBuild.Enabled = $true
    }
}

# ---------------- 界面 ----------------
$form = New-Object System.Windows.Forms.Form
$form.Text = '授权生成器 · WorkBuddy 专家回归测试台'
$form.ClientSize = New-Object System.Drawing.Size(640, 584)
$form.StartPosition = 'CenterScreen'
$form.FormBorderStyle = 'FixedSingle'
$form.MaximizeBox = $false
$form.Font = New-Object System.Drawing.Font('Microsoft YaHei UI', 9)
$form.BackColor = [System.Drawing.Color]::FromArgb(246, 247, 249)

$groupInput = New-Group $form '授权内容' 16 12 608 176
[void](New-Label $groupInput '机器码' 14 32 70 20)
$script:txtMachine = New-Object System.Windows.Forms.TextBox
$script:txtMachine.Location = New-Object System.Drawing.Point(80, 28)
$script:txtMachine.Size = New-Object System.Drawing.Size(410, 26)
$script:txtMachine.Font = New-Object System.Drawing.Font('Consolas', 10)
$groupInput.Controls.Add($script:txtMachine)

$btnLocal = New-Object System.Windows.Forms.Button
$btnLocal.Text = '填入本机'
$btnLocal.Location = New-Object System.Drawing.Point(500, 27)
$btnLocal.Size = New-Object System.Drawing.Size(92, 28)
$groupInput.Controls.Add($btnLocal)

[void](New-Label $groupInput '姓名' 14 76 60 20)
$script:txtName = New-Object System.Windows.Forms.TextBox
$script:txtName.Location = New-Object System.Drawing.Point(80, 72)
$script:txtName.Size = New-Object System.Drawing.Size(190, 26)
$groupInput.Controls.Add($script:txtName)

[void](New-Label $groupInput '天数' 300 76 50 20)
$script:numDays = New-Object System.Windows.Forms.NumericUpDown
$script:numDays.Location = New-Object System.Drawing.Point(350, 72)
$script:numDays.Size = New-Object System.Drawing.Size(90, 26)
$script:numDays.Minimum = 1
$script:numDays.Maximum = 3650
$script:numDays.Value = 90
$groupInput.Controls.Add($script:numDays)

[void](New-Label $groupInput '套餐' 14 120 50 20)
$script:txtPlan = New-Object System.Windows.Forms.TextBox
$script:txtPlan.Location = New-Object System.Drawing.Point(80, 116)
$script:txtPlan.Size = New-Object System.Drawing.Size(160, 26)
$script:txtPlan.Text = 'pro'
$groupInput.Controls.Add($script:txtPlan)
[void](New-Label $groupInput '从今天起算，到期自动锁自动化功能' 260 120 320 20)

$btnGenerate = New-Object System.Windows.Forms.Button
$btnGenerate.Text = '生成并保存…'
$btnGenerate.Location = New-Object System.Drawing.Point(16, 196)
$btnGenerate.Size = New-Object System.Drawing.Size(150, 36)
$btnGenerate.FlatStyle = 'Flat'
$btnGenerate.FlatAppearance.BorderSize = 0
$btnGenerate.BackColor = [System.Drawing.Color]::FromArgb(47, 92, 246)
$btnGenerate.ForeColor = [System.Drawing.Color]::White
$form.Controls.Add($btnGenerate)

$script:btnCopy = New-Object System.Windows.Forms.Button
$script:btnCopy.Text = '复制授权码'
$script:btnCopy.Location = New-Object System.Drawing.Point(176, 196)
$script:btnCopy.Size = New-Object System.Drawing.Size(120, 36)
$script:btnCopy.Enabled = $false
$form.Controls.Add($script:btnCopy)

$groupResult = New-Group $form '结果' 16 240 608 160
$script:txtResult = New-Object System.Windows.Forms.TextBox
$script:txtResult.Location = New-Object System.Drawing.Point(12, 20)
$script:txtResult.Size = New-Object System.Drawing.Size(584, 128)
$script:txtResult.Multiline = $true
$script:txtResult.ReadOnly = $true
$script:txtResult.ScrollBars = 'Vertical'
$script:txtResult.WordWrap = $true
$script:txtResult.BackColor = [System.Drawing.Color]::White
$groupResult.Controls.Add($script:txtResult)

$groupKey = New-Group $form '发码环境' 16 410 608 128
$script:lblKey = New-Label $groupKey '' 14 18 574 62
$script:lblKey.Font = New-Object System.Drawing.Font('Microsoft YaHei UI', 8.5)

$script:btnKeygen = New-Object System.Windows.Forms.Button
$script:btnKeygen.Text = '生成私钥…'
$script:btnKeygen.Location = New-Object System.Drawing.Point(14, 88)
$script:btnKeygen.Size = New-Object System.Drawing.Size(110, 28)
$groupKey.Controls.Add($script:btnKeygen)

$script:btnBuild = New-Object System.Windows.Forms.Button
$script:btnBuild.Text = '构建发码工具'
$script:btnBuild.Location = New-Object System.Drawing.Point(130, 88)
$script:btnBuild.Size = New-Object System.Drawing.Size(130, 28)
$script:btnBuild.Visible = $false
$groupKey.Controls.Add($script:btnBuild)

$btnLedger = New-Object System.Windows.Forms.Button
$btnLedger.Text = '打开台账 CSV'
$btnLedger.Location = New-Object System.Drawing.Point(266, 88)
$btnLedger.Size = New-Object System.Drawing.Size(130, 28)
$groupKey.Controls.Add($btnLedger)

$btnRefresh = New-Object System.Windows.Forms.Button
$btnRefresh.Text = '刷新状态'
$btnRefresh.Location = New-Object System.Drawing.Point(402, 88)
$btnRefresh.Size = New-Object System.Drawing.Size(110, 28)
$groupKey.Controls.Add($btnRefresh)

$script:statusLabel = New-Object System.Windows.Forms.Label
$script:statusLabel.Text = ''
$script:statusLabel.Location = New-Object System.Drawing.Point(16, 546)
$script:statusLabel.Size = New-Object System.Drawing.Size(608, 20)
$script:statusLabel.ForeColor = [System.Drawing.Color]::FromArgb(91, 100, 114)
$form.Controls.Add($script:statusLabel)

$btnGenerate.Add_Click({ Generate-License })
$script:btnCopy.Add_Click({ Copy-Wire })
$btnLocal.Add_Click({ Fill-LocalMachine })
$script:btnKeygen.Add_Click({ New-Key })
$script:btnBuild.Add_Click({ Build-Tool })
$btnLedger.Add_Click({ Open-Ledger })
$btnRefresh.Add_Click({ Refresh-Status })
$form.Add_Shown({ Refresh-Status })

if ($SelfTest) {
    Write-Output 'SELFTEST OK'
    $form.Dispose()
    exit 0
}

[void]$form.ShowDialog()
$form.Dispose()
