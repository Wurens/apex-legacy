$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
. "$PSScriptRoot/env.ps1"
node site/build.mjs
if ($LASTEXITCODE) { throw 'Site build failed' }
node site/check.mjs
if ($LASTEXITCODE) { throw 'Site checks failed' }

Add-Type -AssemblyName System.IO.Compression.FileSystem
$out = Join-Path (Get-Location) 'artifacts'
$folder = Join-Path $out 'site'
$archive = Join-Path $out 'Apex-Legacy-Site.zip'
$stage = Join-Path $out "site-$([guid]::NewGuid()).zip"
$version = (Get-Content -Raw -LiteralPath 'package.json' | ConvertFrom-Json).version
$portable = "Apex-Legacy-$version-windows-x64"
$zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $folder "$portable.zip"))
try {
    foreach ($entry in $zip.Entries) {
        if (!$entry.FullName.StartsWith("$portable/") -or $entry.Name -notin @(
            'apex-legacy.exe','README.md','RECOVERY.md','CHANGELOG.md','REPORT.md',
            'SECURITY.md','THIRD_PARTY_NOTICES.md','THIRD_PARTY_LICENSES.txt','WebView2Loader.dll'
        )) { throw "Unexpected portable file: $($entry.FullName)" }
    }
} finally { $zip.Dispose() }

[IO.Compression.ZipFile]::CreateFromDirectory($folder, $stage, [IO.Compression.CompressionLevel]::Optimal, $false)
$zip = [IO.Compression.ZipFile]::OpenRead($stage)
try {
    if (!$zip.GetEntry('index.html') -or !$zip.GetEntry('en.html') -or $zip.Entries.Count -ne 17) {
        throw 'Unexpected site layout'
    }
    foreach ($entry in $zip.Entries) {
        if ($entry.FullName -match '(^[\\/]|:|\\|\.\.|\.bik|\.bk2|offline-intros|with-intros|\.git)') {
            throw "Unexpected site entry: $($entry.FullName)"
        }
        $stream = $entry.Open()
        try { $actual = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
        finally { $stream.Dispose() }
        $expected = (Get-FileHash -LiteralPath (Join-Path $folder $entry.FullName) -Algorithm SHA256).Hash
        if ($expected -ne $actual) { throw "Site archive mismatch: $($entry.FullName)" }
    }
} finally { $zip.Dispose() }
Move-Item -LiteralPath $stage -Destination $archive -Force
Get-Item -LiteralPath $archive | Select-Object Name,Length
