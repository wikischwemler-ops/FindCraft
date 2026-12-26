@echo off
rem Builds FindCraft (release) and then the installer. The window stays open.
setlocal
cd /d "%~dp0.."
set "LLVM=D:\workspace\tools\llvm-mingw\llvm-mingw-20261202-ucrt-x86_64\bin"
if exist "%LLVM%" set "PATH=%LLVM%;%PATH%"
set "TC="
rustup toolchain list | findstr /c:"gnullvm" >nul && set "TC=+stable-x86_64-pc-windows-gnullvm"
python packaging\make_graphics.py || goto :fail
rem Keep the user name out of the published programs (panic messages contain source paths).
set "RUSTFLAGS=--remap-path-prefix=%USERPROFILE%=user --remap-path-prefix=%CD%=findcraft"
cargo %TC% build --release || goto :fail
python tools\check_private.py target\release\findcraft.exe target\release\findc.exe target\release\findcraft-mcp.exe || goto :fail
set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
"%ISCC%" packaging\findcraft.iss || goto :fail
rem The MCP server belongs to every release, beside the setup.
copy /y target\release\findcraft-mcp.exe dist\ >nul || goto :fail
echo.
echo Done: dist\FindCraft-Setup-*.exe and dist\findcraft-mcp.exe
pause
exit /b 0
:fail
echo.
echo ERROR while building.
pause
exit /b 1
