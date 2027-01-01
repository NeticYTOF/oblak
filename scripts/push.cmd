@echo off
rem Commit-and-push for a tree that has already been committed: the suites run first
rem and a failure stops here. The pre-push hook calls the same check, so a bare
rem git push cannot get past it either.
setlocal
cd /d "%~dp0.."
call scripts\check.cmd
if errorlevel 1 exit /b 1
git push %*
