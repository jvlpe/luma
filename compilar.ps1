$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$tc="$PSScriptRoot\.toolchain"
$env:RUSTUP_HOME="$tc\rustup"
$env:CARGO_HOME="$tc\cargo"
$env:PATH="$env:CARGO_HOME\bin;$tc\mingw64\bin;$env:PATH"
$target='x86_64-pc-windows-gnullvm'
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="x86_64-w64-mingw32-clang.exe"
$env:OUT_DIR="$PSScriptRoot\target"
New-Item -ItemType Directory -Force $env:OUT_DIR | Out-Null
rustc icon.rs --edition 2021 --target $target -C linker=x86_64-w64-mingw32-clang.exe -o target\icon.exe
if ($LASTEXITCODE) {throw 'icon compiler'}
.\target\icon.exe
if ($LASTEXITCODE) {throw 'icon generation'}
$env:CARGO_ENCODED_RUSTFLAGS="-Clink-arg=$env:OUT_DIR\icon.o"
cargo test --release --locked --offline --target $target
if ($LASTEXITCODE) {throw 'test'}
cargo build --release --locked --offline --target $target
if ($LASTEXITCODE) {throw 'build'}
