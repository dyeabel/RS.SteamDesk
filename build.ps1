# Builds dist\com.rs.steamdesk.streamDeckPlugin; double-click it to install.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
# Panic messages contain source paths; keep the user's name out of the program.
cargo build --release --config "build.rustflags=['--remap-path-prefix=$env:USERPROFILE=~']"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$folder = 'dist\com.rs.steamdesk.sdPlugin'
if (Test-Path dist) { Remove-Item dist -Recurse -Force }
New-Item $folder -ItemType Directory | Out-Null
Copy-Item plugin\* $folder -Recurse
Copy-Item target\release\rs-steamdesk.exe $folder
Compress-Archive $folder dist\plugin.zip
Rename-Item dist\plugin.zip com.rs.steamdesk.streamDeckPlugin
Get-Item dist\*.streamDeckPlugin | Select-Object Name, Length
