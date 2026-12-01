@echo off
chcp 65001 >nul
setlocal
title WorkBuddy 专家回归测试台
cd /d "%~dp0"
set ELECTRON_RUN_AS_NODE=
where node >nul 2>nul
if errorlevel 1 (
  echo [错误] 没找到 node，请确认 Node.js 已安装并在 PATH 中。
  pause
  exit /b 1
)
echo 启动本地测试台： http://127.0.0.1:8765
start "" http://127.0.0.1:8765
node server.mjs
pause
