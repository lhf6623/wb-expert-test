@echo off
rem 授权生成器：没有 WScript 时用这个（会闪一下控制台）
start "" powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%~dp0license-maker.ps1"
