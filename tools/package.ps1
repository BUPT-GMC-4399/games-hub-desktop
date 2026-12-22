# Run from a Windows x64 shell with rustup and the MSVC build tools.
param([string]$OutputDirectory = 'dist')
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
Push-Location $project
try {
    cargo build --locked --release --target-dir target
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    cargo build --locked --release --manifest-path examples/echo/Cargo.toml --target-dir target
    if ($LASTEXITCODE -ne 0) { throw 'Echo Bay build failed' }
    $source = Get-Item -LiteralPath 'target/release/games-hub-desktop.exe'
    if ($source.VersionInfo.ProductName -ne 'Games Hub') { throw 'Windows resources missing' }
    $dist = New-Item -ItemType Directory -Path $OutputDirectory -Force
    $binary = Join-Path $dist.FullName 'GamesHub.exe'
    Copy-Item -LiteralPath $source.FullName -Destination $binary -Force
    $hash = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$binary.sha256" -Encoding ascii -Value "$hash  GamesHub.exe"
    $demo = Join-Path $dist.FullName 'EchoBay.exe'
    $html = Join-Path $dist.FullName 'EchoBay.html'
    Copy-Item -LiteralPath 'target/release/echo-bay.exe' -Destination $demo -Force
    Copy-Item -LiteralPath 'examples/echo/index.html' -Destination $html -Force
    $hash = (Get-FileHash -LiteralPath $demo -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$demo.sha256" -Encoding ascii -Value "$hash  EchoBay.exe"
    $zip = Join-Path $dist.FullName 'GamesHub-win-x64.zip'
    Compress-Archive -LiteralPath $binary,"$binary.sha256",$demo,"$demo.sha256",$html,'docs/GPUI-LICENSE','docs/QUICKSTART.md','sdk/games-hub.js','sdk/VOICE.md' -DestinationPath $zip -Force
    Get-Item -LiteralPath $binary,$demo,$html,$zip | Select-Object FullName,Length
} finally {
    Pop-Location
}
