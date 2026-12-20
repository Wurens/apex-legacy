# Dot-source from the project root: . ./scripts/env.ps1
$projectRoot = Split-Path $PSScriptRoot -Parent
if (Test-Path "$projectRoot/.tools/cargo/bin") {
    $env:CARGO_HOME = "$projectRoot/.tools/cargo"
    $env:RUSTUP_HOME = "$projectRoot/.tools/rustup"
    $env:PATH = "$projectRoot/.tools/cargo/bin;" + $env:PATH
}
$localNode = Get-ChildItem "$projectRoot/.tools" -Directory -Filter 'node-*-win-x64' -ErrorAction SilentlyContinue | Select-Object -First 1
if ($localNode) { $env:PATH = $localNode.FullName + ';' + $env:PATH }
$localLlvm = Get-ChildItem "$projectRoot/.tools" -Directory -Filter 'llvm-mingw-*-ucrt-x86_64' -ErrorAction SilentlyContinue | Select-Object -First 1
if ($localLlvm) {
    $env:PATH = $localLlvm.FullName + '/bin;' + $env:PATH
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = 'x86_64-w64-mingw32-clang.exe'
    $env:CC_x86_64_pc_windows_gnu = 'x86_64-w64-mingw32-clang.exe'
    $env:CXX_x86_64_pc_windows_gnu = 'x86_64-w64-mingw32-clang++.exe'
}
if (Test-Path "$projectRoot/.tools/mingw64/bin/gcc.exe") {
    $env:PATH = "$projectRoot/.tools/mingw64/bin;" + $env:PATH
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = 'gcc.exe'
    $env:CC_x86_64_pc_windows_gnu = 'gcc.exe'
    $env:CXX_x86_64_pc_windows_gnu = 'g++.exe'
}
