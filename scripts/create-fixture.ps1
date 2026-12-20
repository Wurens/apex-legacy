param([string]$Name = 'gui-smoke')
$ErrorActionPreference = 'Stop'
if ($Name -notmatch '^[a-z0-9-]+$') { throw 'Use an alphanumeric fixture name' }
$projectRoot = Split-Path $PSScriptRoot -Parent
$fixtureRoot = Join-Path $projectRoot ".test-data/$Name"
if (Test-Path -LiteralPath $fixtureRoot) { throw 'Fixture already exists; choose a fresh name' }
New-Item -ItemType Directory -Path "$fixtureRoot/game/media", "$fixtureRoot/data/library", "$fixtureRoot/data/backups" -Force | Out-Null
# Synthetic structural Bink containers. Not playable video or game resources.
function Write-FixtureBink([string]$Path, [byte]$Value) {
    $buffer = New-Object byte[] 128
    [Text.Encoding]::ASCII.GetBytes('BIKi').CopyTo($buffer, 0)
    $fields = @{ 4=120; 8=1; 12=76; 16=1; 20=1920; 24=1080; 28=30; 32=1; 44=53; 48=128 }
    foreach ($offset in $fields.Keys) { [BitConverter]::GetBytes([uint32]$fields[$offset]).CopyTo($buffer, $offset) }
    for ($index=52; $index -lt $buffer.Length; $index++) { $buffer[$index]=$Value }
    [IO.File]::WriteAllBytes($Path, $buffer)
}
Write-FixtureBink "$fixtureRoot/game/media/respawn.bik" 1
Write-FixtureBink "$fixtureRoot/import.bik" 2
$settings = @{
    language='ru'; notifications=$true
    game=@{ media_dir=('\\?\' + [IO.Path]::GetFullPath("$fixtureRoot/game/media")); platform='manual' }
    library_dir=('\\?\' + [IO.Path]::GetFullPath("$fixtureRoot/data/library"))
    backup_dir=('\\?\' + [IO.Path]::GetFullPath("$fixtureRoot/data/backups"))
}
[IO.File]::WriteAllText("$fixtureRoot/data/settings.json", ($settings | ConvertTo-Json -Depth 4), [Text.UTF8Encoding]::new($false))
Write-Output $fixtureRoot
