@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"
set "SCRIPT=%~dp0scripts\launch-workbuddy.ps1"
if not exist "%SCRIPT%" (
  echo [错误] 缺少启动脚本：%SCRIPT%
  pause
  exit /b 1
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%SCRIPT%"
if errorlevel 1 pause
exit /b %ERRORLEVEL%
