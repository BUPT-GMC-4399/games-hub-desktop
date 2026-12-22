# Run from a Windows x64 shell with rustup and the MSVC build tools.
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
Push-Location $project
try {
    cargo build --locked --release --target-dir target
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    $source = Get-Item -LiteralPath 'target/release/games-hub-desktop.exe'
    if ($source.VersionInfo.ProductName -ne 'Games Hub') { throw 'Windows resources missing' }
    $dist = New-Item -ItemType Directory -Path 'dist' -Force
    $binary = Join-Path $dist.FullName 'GamesHub.exe'
    Copy-Item -LiteralPath $source.FullName -Destination $binary -Force
    $hash = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$binary.sha256" -Encoding ascii -Value "$hash  GamesHub.exe"
    $zip = Join-Path $dist.FullName 'GamesHub-win-x64.zip'
    Compress-Archive -LiteralPath $binary,"$binary.sha256",'docs/GPUI-LICENSE','docs/QUICKSTART.md' -DestinationPath $zip -Force
    Get-Item -LiteralPath $binary,$zip | Select-Object FullName,Length
} finally {
    Pop-Location
}
