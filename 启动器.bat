@echo off
chcp 65001 >nul
cd /d "%~dp0"
title 教学大屏 - Rust 后端
echo 1. 开发模式：Rust 后端 + 管理端 + 大屏
echo 2. 仅启动 Rust 后端
echo 3. 构建全部应用
echo 4. 启动构建后的单端口应用
echo 0. 退出
set /p "choice=请选择: "
if "%choice%"=="1" call npm run dev
if "%choice%"=="2" call npm run dev:backend
if "%choice%"=="3" call npm run build
if "%choice%"=="4" call npm start
if "%choice%"=="0" exit /b 0
pause
