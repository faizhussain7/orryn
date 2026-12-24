$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

$setup = (Get-Item dist/Orryn-*-setup.exe).FullName
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$log = Join-Path $env:RUNNER_TEMP 'setup.log'
$run = Start-Process $setup -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER', '/TASKS=desktop', "/LOG=$log" -Wait -PassThru
if ($run.ExitCode -ne 0) { Get-Content $log -Tail 40; throw "Setup ended with $($run.ExitCode)" }

$listing = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{0E2BB372-1F46-4A8F-9864-5E058B2FD709}_is1'
$entry = Get-ItemProperty $listing
$place = $entry.InstallLocation.TrimEnd('\')
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Orryn.lnk'
$desk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Orryn.lnk'
if ($entry.DisplayName -ne 'Orryn' -or $entry.DisplayVersion -ne $version) { throw "Listed as $($entry.DisplayName) $($entry.DisplayVersion)" }
foreach ($file in "$place\orryn.exe", "$place\orryn-browser.exe", "$place\onnxruntime.dll", "$place\vcruntime140.dll", $menu, $desk) {
  if (-not (Test-Path $file)) { throw "$file is missing" }
}

$app = Start-Process "$place\orryn.exe" -PassThru
foreach ($second in 1..40) {
  Start-Sleep 1
  $app.Refresh()
  if ($app.HasExited) { throw "The installed app closed with $($app.ExitCode)" }
  if ($app.MainWindowTitle -like '*Orryn*') { break }
}
if ($app.MainWindowTitle -notlike '*Orryn*') { throw 'The installed app did not open' }
$app.Kill()
$app.WaitForExit()

New-Item "$place\later.dll" -ItemType File | Out-Null
Start-Process "$place\unins000.exe" -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait
foreach ($second in 1..20) {
  if (-not (Test-Path $place)) { break }
  Start-Sleep 1
}
foreach ($left in $place, $menu, $desk, $listing) {
  if (Test-Path $left) { throw "$left was left behind" }
}
Write-Host "Setup installed Orryn $version for this account, opened it and removed it again"
