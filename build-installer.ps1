param(
    [string]$Version = '1.0.0'
)
$ErrorActionPreference = 'Stop'

$root = $PSScriptRoot
$packDir = Join-Path $env:TEMP 'rog-aura-rs-pack'
$outDir = Join-Path $root 'releases'
$exeSrc = Join-Path $root 'target\release\rog-aura-studio.exe'

if (-not (Test-Path $exeSrc)) {
    throw "Release binary not found: $exeSrc"
}

if (Test-Path $packDir) { Remove-Item $packDir -Recurse -Force }
if (Test-Path $outDir) { Remove-Item $outDir -Recurse -Force }
New-Item -ItemType Directory -Path $packDir, $outDir -Force | Out-Null

Copy-Item $exeSrc (Join-Path $packDir 'rog-aura-studio.exe') -Force

Push-Location $root
try {
    dotnet tool restore
    if ($LASTEXITCODE -ne 0) { throw "dotnet tool restore failed" }

    dotnet tool run vpk -- pack `
        --runtime win-x64 `
        --packId RogAuraStudio `
        --packVersion $Version `
        --packDir $packDir `
        --mainExe rog-aura-studio.exe `
        --packTitle 'ROG Aura Studio' `
        --packAuthors 'Vyacheslav' `
        --icon (Join-Path $root 'assets\app.ico') `
        --shortcuts 'Desktop,StartMenuRoot' `
        --outputDir $outDir `
        --splashImage (Join-Path $root 'assets\splash.png') `
        --splashProgressColor '#E11D48'
    if ($LASTEXITCODE -ne 0) { throw "vpk pack failed" }
}
finally {
    Pop-Location
    Remove-Item $packDir -Recurse -Force -ErrorAction SilentlyContinue
}

Copy-Item $exeSrc 'C:\Users\Vyacheslav\Desktop\RogAuraStudio.exe' -Force
Copy-Item (Join-Path $outDir 'RogAuraStudio-win-Setup.exe') 'C:\Users\Vyacheslav\Desktop\RogAuraStudio-Setup.exe' -Force

Get-Item 'C:\Users\Vyacheslav\Desktop\RogAuraStudio.exe', 'C:\Users\Vyacheslav\Desktop\RogAuraStudio-Setup.exe' |
    Select-Object FullName, Length
