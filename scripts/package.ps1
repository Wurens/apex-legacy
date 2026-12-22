param([string]$Target = 'x86_64-pc-windows-gnu')
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
if ($Target -notin @('x86_64-pc-windows-gnu','x86_64-pc-windows-msvc')) { throw 'Unsupported target' }
$releaseRoot = Join-Path (Get-Location) "target/$Target/release"
$outputRoot = Join-Path (Get-Location) 'artifacts'
$packageName = 'Apex-Legacy-0.2.5-windows-x64'
$portableRoot = Join-Path $outputRoot $packageName
$executable = Join-Path $releaseRoot 'apex-legacy.exe'
$installer = Join-Path $releaseRoot 'bundle/nsis/Apex Legacy_0.2.5_x64-setup.exe'
$loader = Join-Path $releaseRoot 'WebView2Loader.dll'
$payload = @($executable, 'README.md', 'RECOVERY.md', 'CHANGELOG.md', 'REPORT.md', 'SECURITY.md', 'THIRD_PARTY_NOTICES.md', 'THIRD_PARTY_LICENSES.txt')
if ($Target -eq 'x86_64-pc-windows-gnu' -or (Test-Path -LiteralPath $loader -PathType Leaf)) {
    $payload += $loader
}
foreach ($required in ($payload + $installer)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) { throw "Missing release file: $required" }
}
New-Item -ItemType Directory -Path $portableRoot -Force | Out-Null
Copy-Item -LiteralPath 'THIRD_PARTY_LICENSES.txt' -Destination $outputRoot -Force
Copy-Item -LiteralPath $installer -Destination $outputRoot -Force
# The portable directory can contain unrelated local files. Never archive it recursively.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = Join-Path $outputRoot "$packageName.zip"
$stage = Join-Path $outputRoot "$packageName-$([guid]::NewGuid()).zip"
$expected = @{}
$zip = [IO.Compression.ZipFile]::Open($stage, [IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($source in $payload) {
        $name = Split-Path $source -Leaf
        $dest = Join-Path $portableRoot $name
        Copy-Item -LiteralPath $source -Destination $dest -Force
        $entry = "$packageName/$name"
        $expected[$entry] = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $dest, $entry) | Out-Null
    }
} finally { $zip.Dispose() }

$zip = [IO.Compression.ZipFile]::OpenRead($stage)
try {
    foreach ($entry in $zip.Entries) {
        $stream = $entry.Open()
        try { $actual = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
        finally { $stream.Dispose() }
        if ($expected[$entry.FullName] -ne $actual) { throw "Unexpected or corrupt entry: $($entry.FullName)" }
        $expected.Remove($entry.FullName)
    }
    if ($expected.Count) { throw "Missing entries: $($expected.Keys)" }
} finally { $zip.Dispose() }
Move-Item -LiteralPath $stage -Destination $archive -Force
$hashFiles = @($archive, (Join-Path $outputRoot 'Apex Legacy_0.2.5_x64-setup.exe'), (Join-Path $portableRoot 'apex-legacy.exe'))
if ($payload -contains $loader) { $hashFiles += "$portableRoot/WebView2Loader.dll" }
$lines = foreach ($file in $hashFiles) {
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    $relative = $file.Substring($outputRoot.Length + 1).Replace('\','/')
    "$hash  $relative"
}
$lines | Set-Content -LiteralPath "$outputRoot/SHA256SUMS.txt" -Encoding ascii
Get-Item -LiteralPath $archive, (Join-Path $outputRoot 'Apex Legacy_0.2.5_x64-setup.exe') | Select-Object Name,Length
