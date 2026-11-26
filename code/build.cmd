@echo off
setlocal
cd /d "%~dp0"

rem cargo: prefer user install, fall back to PATH
set "CARGO=%USERPROFILE%\.cargo\bin\cargo.exe"
if not exist "%CARGO%" set "CARGO=cargo"

rem Rust msvc target needs link.exe; call vcvars if present (single line, no nested blocks)
if exist "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul

"%CARGO%" build --release
if errorlevel 1 goto fail

copy /Y "target\release\token-ball.exe" "..\token-ball.exe" >nul
if errorlevel 1 goto copyfail
echo.
echo Build OK: ..\token-ball.exe
pause
exit /b 0

:copyfail
echo Copy failed: ..\token-ball.exe is in use. Quit the running ball and build again.
pause
exit /b 1

:fail
echo Build failed.
pause
exit /b 1
