@echo off
rem Stop Lookout Studio: asks it to close first, then makes sure it is gone.
rem Double-click this file (or its shortcut). Ctrl+Alt+Q does the same while Lookout runs.
tasklist /FI "IMAGENAME eq lookout-studio.exe" | find /I "lookout-studio.exe" >nul
if errorlevel 1 (
    echo Lookout is not running.
    ping -n 3 127.0.0.1 >nul
    exit /b 0
)
taskkill /IM lookout-studio.exe >nul 2>&1
ping -n 3 127.0.0.1 >nul
tasklist /FI "IMAGENAME eq lookout-studio.exe" | find /I "lookout-studio.exe" >nul
if not errorlevel 1 taskkill /F /IM lookout-studio.exe >nul 2>&1
echo Lookout stopped.
ping -n 3 127.0.0.1 >nul
