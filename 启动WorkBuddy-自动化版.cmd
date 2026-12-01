@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"
rem 关键：清掉这个变量，否则 WorkBuddy 会被当成 node 运行，界面一闪就退
set ELECTRON_RUN_AS_NODE=
set PORT=9333
set EXE=C:\Program Files\WorkBuddy\WorkBuddy.exe

powershell -NoProfile -Command "try { $null = Invoke-WebRequest 'http://127.0.0.1:9333/json/list' -TimeoutSec 2 -UseBasicParsing; exit 0 } catch { exit 1 }"
if %ERRORLEVEL%==0 (
  echo 自动化通道已就绪，无需重启。
  exit /b 0
)

tasklist /FI "IMAGENAME eq WorkBuddy.exe" | find /I "WorkBuddy.exe" >nul
if %ERRORLEVEL%==0 (
  echo 正在重启 WorkBuddy 以开启自动化通道...
  taskkill /IM WorkBuddy.exe /F >nul 2>&1
  timeout /t 3 /nobreak >nul
)

start "" "%EXE%" --remote-debugging-port=%PORT%
echo 已用自动化通道启动 WorkBuddy（端口 %PORT%）。
exit /b 0
