# SPDX-License-Identifier: GPL-3.0-or-later
# Run only on a disposable Windows runner. This exercises the real user PATH.
param([string]$Exe)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Requires a GitHub-hosted runner'
}
$root = Join-Path $env:RUNNER_TEMP 'video test'
$player = "$root\MPV Player"
$dict = "$root\GoldenDict"
$config = "$player\portable_config"
New-Item -ItemType Directory -Path "$config\scripts\mpvacious", $dict | Out-Null
Set-Content "$config\scripts\mpvacious\main.lua" '-- Existing script'
Copy-Item "$env:SystemRoot\System32\where.exe" "$player\mpv.exe"
Copy-Item "$env:SystemRoot\System32\where.exe" "$dict\GoldenDict.exe"
$setup = @('setup-video','--data-dir',"$root\data",'--mpv',"$player\mpv.exe",'--goldendict',"$dict\GoldenDict.exe")
function Read-UserPath {
    (Get-Item 'HKCU:\Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames')
}
$before = Read-UserPath
& $Exe @setup --dry-run
if ($LASTEXITCODE -or (Read-UserPath) -cne $before) { throw 'Preview changed PATH or failed' }
foreach ($pass in 1,2) {
    & $Exe @setup --yes
    if ($LASTEXITCODE) { throw 'Video setup failed' }
    foreach ($dir in $player,$dict) {
        if (@((Read-UserPath) -split ';' | Where-Object { $_ -eq $dir }).Count -ne 1) { throw "PATH mismatch for $dir" }
    }
}
if (!(Test-Path "$config\script-opts\gd-arabic.conf")) { throw 'Portable profile missing' }
& $Exe uninstall-video --data-dir "$root\data"
if ($LASTEXITCODE -or (Read-UserPath) -cne $before) { throw 'Video rollback failed' }
