@echo off
rem Turns on the Git hooks in .githooks (new branches only as prefix/name). Run once per clone.
cd /d "%~dp0.."
git config core.hooksPath .githooks || (echo Git not found. & pause & exit /b 1)
echo Git hooks are on: new branches must use two levels, e.g. fix/preview-height.
echo Rules: .githooks\branch-rules.json
pause
