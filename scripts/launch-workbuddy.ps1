# 以自动化通道（调试端口）启动 WorkBuddy。
# 路径不再写死：注册表 workbuddy:// → App Paths → 常见目录 → 正在运行的进程，取第一个存在的。
param(
    [int]$Port = 9333,
    [switch]$DetectOnly
)

$ErrorActionPreference = 'Stop'

function Test-Port {
    try {
        # 直连 127.0.0.1 并绕开系统代理：开了代理时 Invoke-WebRequest 会超时，
        # 明明端口通着也会被当成没开，白白重启一次 WorkBuddy
        $request = [System.Net.WebRequest]::Create("http://127.0.0.1:$Port/json/list")
        $request.Proxy = $null
        $request.Timeout = 2000
        $response = $request.GetResponse()
        $response.Close()
        return $true
    } catch { return $false }
}

function Find-WorkBuddy {
    $candidates = @()

    foreach ($key in @(
        'Registry::HKEY_CLASSES_ROOT\workbuddy\shell\open\command',
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\WorkBuddy.exe',
        'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\WorkBuddy.exe'
    )) {
        $value = (Get-ItemProperty -Path $key -ErrorAction SilentlyContinue).'(default)'
        if ($value) {
            if ($value -match '^\s*"([^"]+)"') { $candidates += $matches[1] }
            else { $candidates += ($value -split '\s+')[0] }
        }
    }

    if ($env:ProgramFiles) { $candidates += (Join-Path $env:ProgramFiles 'WorkBuddy\WorkBuddy.exe') }
    $x86 = [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    if ($x86) { $candidates += (Join-Path $x86 'WorkBuddy\WorkBuddy.exe') }
    if ($env:LOCALAPPDATA) { $candidates += (Join-Path $env:LOCALAPPDATA 'Programs\WorkBuddy\WorkBuddy.exe') }

    # 5.12 起真正在跑的是 WorkBuddy-app.exe（根目录的 WorkBuddy.exe 只是启动器）
    $running = Get-Process -Name 'WorkBuddy', 'WorkBuddy-app' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path } | Select-Object -First 1
    if ($running) { $candidates += $running.Path }

    foreach ($path in $candidates) {
        if (-not $path) { continue }
        $leaf = Split-Path -Leaf $path
        if (($leaf -eq 'WorkBuddy.exe' -or $leaf -eq 'WorkBuddy-app.exe') -and (Test-Path -LiteralPath $path)) { return $path }
    }
    return $null
}

$exe = Find-WorkBuddy
if (-not $exe) {
    Write-Output '[错误] 没找到 WorkBuddy.exe。可以先打开测试台，用「浏览…」指定一次路径。'
    exit 1
}

if ($DetectOnly) {
    Write-Output $exe
    exit 0
}

if (Test-Port) {
    Write-Output "自动化通道已就绪（端口 $Port），无需重启。"
    exit 0
}

$mainNames = @('WorkBuddy', 'WorkBuddy-app')
$running = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $mainNames -contains $_.ProcessName })
if ($running.Count -gt 0) {
    Write-Output '正在重启 WorkBuddy 以开启自动化通道…'
    $running | Stop-Process -Force -ErrorAction SilentlyContinue
    # 等进程真正退出：旧实例没退干净时，新实例会被单实例逻辑转给旧实例，新端口起不来
    $deadline = (Get-Date).AddSeconds(10)
    while ((Get-Date) -lt $deadline) {
        $left = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $mainNames -contains $_.ProcessName })
        if ($left.Count -eq 0) { break }
        Start-Sleep -Milliseconds 200
    }
}

# 关键：清掉这个变量，否则 Electron 会当成 node 运行，界面一闪就退
Remove-Item Env:\ELECTRON_RUN_AS_NODE -ErrorAction SilentlyContinue

Start-Process -FilePath $exe -ArgumentList "--remote-debugging-port=$Port"
Write-Output "已用自动化通道启动 WorkBuddy：$exe（端口 $Port）"
