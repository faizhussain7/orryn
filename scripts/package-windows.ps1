param([string]$Built = 'target/release')

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$ship = 'dist/windows'
Remove-Item $ship -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $ship | Out-Null

Copy-Item "$Built/orryn.exe", "$Built/orryn-browser.exe", LICENSE, NOTICE, THIRD_PARTY_NOTICES.md $ship
Get-ChildItem "$Built/*.dll" | Where-Object Name -ne 'orryn.dll' | Copy-Item -Destination $ship

$programs = ${env:ProgramFiles(x86)}
$studio = & "$programs/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products * -property installationPath
$runtime = Get-ChildItem "$studio/VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
foreach ($name in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
  Copy-Item (Join-Path $runtime.FullName $name) $ship
}

& "$programs/Inno Setup 6/ISCC.exe" /Qp "/DVersion=$version" "/DFiles=$(Resolve-Path $ship)" "/DOut=$(Resolve-Path dist)" packaging/windows/orryn.iss
if ($LASTEXITCODE -ne 0) { throw 'The setup could not be built' }
Get-ChildItem $ship, dist/*.exe | Format-Table Name, Length | Out-String | Write-Host
