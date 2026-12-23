@echo off
setlocal
pushd "%~dp0"
where cargo >nul 2>nul
if errorlevel 1 (
    echo Rust MSVC tooling is required. Install Rust and the Visual Studio C++ build tools.
    popd
    exit /b 1
)

cargo build --release --target x86_64-pc-windows-msvc
if errorlevel 1 goto failed
cargo build --release --target aarch64-pc-windows-msvc
if errorlevel 1 goto failed
set "HOST_ARCH=%PROCESSOR_ARCHITECTURE%"
if defined PROCESSOR_ARCHITEW6432 set "HOST_ARCH=%PROCESSOR_ARCHITEW6432%"
set "ROOT_TARGET=x86_64-pc-windows-msvc"
if /i "%HOST_ARCH%"=="ARM64" set "ROOT_TARGET=aarch64-pc-windows-msvc"
copy /y "target\%ROOT_TARGET%\release\OLEDSaver.exe" "OLEDSaver.exe" >nul
if errorlevel 1 goto failed

echo Rust x64 and ARM64 builds complete. Root OLEDSaver.exe uses %ROOT_TARGET%.
echo Keep app.ico beside each executable.
popd
exit /b 0

:failed
echo Build failed.
popd
exit /b 1
