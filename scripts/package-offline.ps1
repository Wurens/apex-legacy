# Build a separate local installer from user-supplied catalog files only.
param([ValidateSet('x86_64-pc-windows-gnu','x86_64-pc-windows-msvc')][string]$Target = 'x86_64-pc-windows-gnu')
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
. "$PSScriptRoot/env.ps1"
$root = (Get-Location).Path
$source = Join-Path $root 'offline-intros'
$catalog = Get-Content -Raw -Encoding utf8 -LiteralPath 'crates/core/src/seasons.json' | ConvertFrom-Json
$files = @($catalog | ForEach-Object { $_.variants })
if ($files.Count -ne 28) { throw 'Expected 28 catalog files' }
function Assert-PackItem($Item) {
    if ($Item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Links are not accepted in offline-intros' }
}
if (-not (Test-Path -LiteralPath $source -PathType Container)) { throw 'Provide authorized files in offline-intros first' }
Assert-PackItem (Get-Item -LiteralPath $source)
$resources = @{}
foreach ($entry in $files) {
    $name = $entry.file
    if ($name -cnotmatch '^respawn_[0-9]{2}(pb)?\.bik$') { throw 'Invalid catalog name' }
    $path = Join-Path $source $name
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { continue }
    $item = Get-Item -LiteralPath $path
    Assert-PackItem $item
    if ($item.Length -ne $entry.size -or (Get-FileHash -LiteralPath $item.FullName).Hash -ne $entry.sha256) {
        throw "Unexpected size or SHA-256 for $name"
    }
    $resources.Add("../offline-intros/$name", "intros/$name")
}
if (!$resources.Count) { throw 'No catalog files in offline-intros' }
Write-Output "Validated $($resources.Count) bundled intros"
# Use a separate bundle target to avoid overwriting the regular installer.
$oldTarget = $env:CARGO_TARGET_DIR
try {
    $env:CARGO_TARGET_DIR = Join-Path $root ("target/offline-" + [guid]::NewGuid())
    $release = Join-Path $env:CARGO_TARGET_DIR "$Target/release"
    New-Item -ItemType Directory -Path $release -Force | Out-Null
    $regular = Join-Path $root "target/$Target/release"
    Copy-Item -LiteralPath "$regular/apex-legacy.exe" -Destination $release
    if ($Target -eq 'x86_64-pc-windows-gnu' -or (Test-Path -LiteralPath "$regular/WebView2Loader.dll")) {
        Copy-Item -LiteralPath "$regular/WebView2Loader.dll" -Destination $release
    }
    $config = Join-Path $env:CARGO_TARGET_DIR 'pack.json'
    $json = @{ bundle = @{ resources = $resources } } | ConvertTo-Json -Depth 4
    [IO.File]::WriteAllText($config, $json, [Text.UTF8Encoding]::new($false))
    npm.cmd run tauri bundle -- --target $Target --bundles nsis --config $config
    if ($LASTEXITCODE) { throw 'Offline bundle failed' }
    $script = Get-ChildItem -LiteralPath $release -Recurse -Filter installer.nsi | Select-Object -First 1
    $lines = @(Select-String -LiteralPath $script.FullName -Pattern '^\s*File .*\.bik"\s*$')
    if ($lines.Count -ne $resources.Count) { throw 'Incorrect NSIS resource count' }
    foreach ($relative in $resources.Values) {
        $targetName = $relative.Replace('/', '\')
        if (!($lines | Where-Object { $_.Line.Contains("/oname=$targetName`"") })) { throw "Missing $relative" }
    }
    $out = Join-Path $root 'artifacts'
    $portable = Join-Path $out 'Apex-Legacy-0.2.5-with-intros'
    $destination = Join-Path $out 'Apex-Legacy-0.2.5-x64-with-intros-setup.exe'
    New-Item -ItemType Directory -Force -Path "$portable/intros" | Out-Null
    Assert-PackItem (Get-Item -LiteralPath $portable)
    Assert-PackItem (Get-Item -LiteralPath "$portable/intros")
    Copy-Item -LiteralPath "$release/bundle/nsis/Apex Legacy_0.2.5_x64-setup.exe" -Destination $destination -Force
    $payload = @("$regular/apex-legacy.exe", 'README.md', 'RECOVERY.md', 'SECURITY.md', 'THIRD_PARTY_LICENSES.txt', 'THIRD_PARTY_NOTICES.md')
    if (Test-Path -LiteralPath "$regular/WebView2Loader.dll") { $payload += "$regular/WebView2Loader.dll" }
    $checks = @($destination)
    foreach ($file in $payload) {
        $dest = Join-Path $portable (Split-Path $file -Leaf)
        Copy-Item -LiteralPath $file -Destination $dest -Force
        $checks += $dest
    }
    foreach ($entry in $files) {
        $name = $entry.file
        if (!$resources.ContainsKey("../offline-intros/$name")) { continue }
        $dest = Join-Path $portable "intros/$name"
        Copy-Item -LiteralPath "$source/$name" -Destination $dest -Force
        if ((Get-FileHash -LiteralPath $dest).Hash -ne $entry.sha256) { throw "Copy failed: $name" }
        $checks += $dest
    }
    $manifest = foreach ($file in $checks) {
        $relative = $file.Substring($out.Length + 1).Replace('\','/')
        $hash = (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant()
        "$hash  $relative"
    }
    $manifest | Set-Content -LiteralPath "$out/SHA256SUMS-with-intros.txt" -Encoding ascii
    Get-Item -LiteralPath $destination | Select-Object Name,Length
} finally {
    $env:CARGO_TARGET_DIR = $oldTarget
}
