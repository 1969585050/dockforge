@echo off
setlocal EnableExtensions DisableDelayedExpansion
chcp 65001 >nul

set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

set "RELEASE_EXE=%ROOT%\target\release\dockforge-app.exe"
set "REBUILD=0"
if not exist "%RELEASE_EXE%" set "REBUILD=1"
if /I "%~1"=="--rebuild" set "REBUILD=1"
if "%REBUILD%"=="0" goto :stop_previous

pushd "%ROOT%" || goto :fail
setlocal
echo [DockForge] 开始构建自包含正式版...
where /q cargo && goto :cargo_ready
if defined CARGO_HOME if exist "%CARGO_HOME%\bin\cargo.exe" goto :use_cargo_home
if not exist "%ROOT%\.tools\cargo\bin\cargo.exe" (
    echo [DockForge] 找不到 Cargo。请安装 Rust stable MSVC，或按 README.md 配置项目内的便携 Rust 工具链。
    goto :build_failed
)
set "CARGO_HOME=%ROOT%\.tools\cargo"
set "RUSTUP_HOME=%ROOT%\.tools\rustup"

:use_cargo_home
set "PATH=%CARGO_HOME%\bin;%PATH%"

:cargo_ready
call cargo --version
if errorlevel 1 goto :build_failed

if not exist "%ROOT%\frontend\node_modules" (
    echo [DockForge] 安装前端依赖...
    call pnpm --dir "%ROOT%\frontend" install
    if errorlevel 1 goto :build_failed
)

echo [DockForge] 构建前端静态资源...
call pnpm --dir "%ROOT%\frontend" build
if errorlevel 1 goto :build_failed

:stop_previous
REM 在替换或启动正式版程序前结束旧实例。
taskkill /F /IM dockforge-app.exe >nul 2>nul
if "%REBUILD%"=="0" goto :run

echo [DockForge] 编译正式版桌面程序（启用 custom-protocol）...
call cargo build --release -p dockforge-app --features custom-protocol
if errorlevel 1 goto :build_failed
endlocal
popd

if not exist "%RELEASE_EXE%" goto :fail

:run
echo [DockForge] 正在运行（点击停止按钮或关闭窗口即可退出）...
"%RELEASE_EXE%"
set "APP_ERR=%errorlevel%"
if not "%APP_ERR%"=="0" (
    echo [DockForge] 程序异常退出，退出码: %APP_ERR%
    exit /b %APP_ERR%
)
exit /b 0

:build_failed
endlocal
popd
:fail
echo.
echo [DockForge] 启动或构建失败，请检查上方错误信息。
pause
exit /b 1
