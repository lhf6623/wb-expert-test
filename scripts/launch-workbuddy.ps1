# 以自动化通道（调试端口）启动 WorkBuddy。
# 路径不再写死：注册表 workbuddy:// → App Paths → 常见目录 → 正在运行的进程，取第一个存在的。
param(
    [int]$Port = 9333,
    [switch]$DetectOnly
)

$ErrorActionPreference = 'Stop'

function Test-Port {
    try { $null = Invoke-WebRequest "http://127.0.0.1:$Port/json/list" -TimeoutSec 2 -UseBasicParsing; return $true }
    catch { return $false }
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

    $running = Get-Process -Name 'WorkBuddy*' -ErrorAction SilentlyContinue | Where-Object { $_.Path } | Select-Object -First 1
    if ($running) { $candidates += $running.Path }

    foreach ($path in $candidates) {
        if ($path -and ($path -like '*WorkBuddy.exe') -and (Test-Path -LiteralPath $path)) { return $path }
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

$running = Get-Process -Name 'WorkBuddy' -ErrorAction SilentlyContinue
if ($running) {
    Write-Output '正在重启 WorkBuddy 以开启自动化通道…'
    $running | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 3
}

# 关键：清掉这个变量，否则 Electron 会当成 node 运行，界面一闪就退
Remove-Item Env:\ELECTRON_RUN_AS_NODE -ErrorAction SilentlyContinue

Start-Process -FilePath $exe -ArgumentList "--remote-debugging-port=$Port"
Write-Output "已用自动化通道启动 WorkBuddy：$exe（端口 $Port）"
