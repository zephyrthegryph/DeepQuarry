@echo off
setlocal
rem Build exactly this checkout; Bun's shared transpiler cache can cross worktrees, so each checkout keeps its own.
for %%I in ("%~dp0..\..") do set "DQ_BUILD_ROOT=%%~fI"
set "BUN_RUNTIME_TRANSPILER_CACHE_PATH=%DQ_BUILD_ROOT%\data\bun-transpiler-cache"
if not exist "%BUN_RUNTIME_TRANSPILER_CACHE_PATH%" mkdir "%BUN_RUNTIME_TRANSPILER_CACHE_PATH%"
"%~dp0\..\bootstrap\javascript.bat" "%~dp0\build.ts" %*
