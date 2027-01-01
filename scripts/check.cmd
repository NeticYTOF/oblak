@echo off
rem The one place that decides whether a tree may be pushed. Runs both suites and
rem exits non-zero on the first failure, so a red test can never reach origin.
setlocal
cd /d "%~dp0.."
echo [check] cargo test
cargo test --quiet
if errorlevel 1 goto :fail
echo [check] go vet
pushd sidecar
go vet ./...
if errorlevel 1 goto :failgo
echo [check] go test
go test -count=1 ./...
if errorlevel 1 goto :failgo
popd
echo [check] all green
exit /b 0
:failgo
popd
:fail
echo [check] FAILED - nothing is pushed
exit /b 1
