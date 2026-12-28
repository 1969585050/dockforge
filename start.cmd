@echo off
setlocal
chcp 65001 >nul

set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

set "RELEASE_EXE=%ROOT%\target\release\dockforge-app.exe"
set "REBUILD=0"
if /I "%~1"=="--rebuild" set "REBUILD=1"

REM 幂等前置清理：结束残留旧实例，保证同一时刻只有一个窗口
taskkill /F /IM dockforge-app.exe >nul 2>nul

if "%REBUILD%"=="1" goto :build
if exist "%RELEASE_EXE%" goto :run

:build
echo [DockForge] 开始构建自包含正式版...

if not exist "%ROOT%\frontend\node_modules" (
    echo [DockForge] 安装前端依赖...
    call pnpm --dir "%ROOT%\frontend" install
    if errorlevel 1 goto :fail
)

echo [DockForge] 构建前端静态资源...
call pnpm --dir "%ROOT%\frontend" build
if errorlevel 1 goto :fail

echo [DockForge] 编译正式版桌面程序（启用 custom-protocol）...
pushd "%ROOT%"
call cargo build --release -p dockforge-app --features custom-protocol
set "BUILD_ERR=%errorlevel%"
popd
if not "%BUILD_ERR%"=="0" goto :fail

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

:fail
echo.
echo [DockForge] 启动或构建失败，请检查上方错误信息。
pause
exit /b 1
