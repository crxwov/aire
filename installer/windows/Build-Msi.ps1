param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$ProductVersion,
    [string]$Dotnet = 'E:\projects\tools\dotnet\dotnet.exe',
    [string]$OutputDir = ''
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = Join-Path $repoRoot "build\aire-$ProductVersion"
}
$exePath = Join-Path $repoRoot 'target\release\aire.exe'
$licensePath = Join-Path $repoRoot 'LICENSE'
$iconPath = Join-Path $repoRoot 'assets\icons\aire.ico'

foreach ($f in @($exePath, $licensePath, $iconPath)) {
    if (!(Test-Path -LiteralPath $f -PathType Leaf)) {
        throw "Missing required payload file: $f"
    }
}

$stageDir = Join-Path $OutputDir 'stage'
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
Copy-Item -LiteralPath $exePath -Destination (Join-Path $stageDir 'aire.exe') -Force
Copy-Item -LiteralPath $licensePath -Destination (Join-Path $stageDir 'LICENSE') -Force
Copy-Item -LiteralPath $iconPath -Destination (Join-Path $stageDir 'aire.ico') -Force

# Deterministic ProductCode derived from namespace + version
$sha = [System.Security.Cryptography.SHA256]::Create()
$hashBytes = $sha.ComputeHash([System.Text.Encoding]::UTF8.GetBytes("DEYTT.Aire.Windows:$ProductVersion"))
$guidBytes = New-Object byte[] 16
[Array]::Copy($hashBytes, 0, $guidBytes, 0, 16)
$productCode = ([Guid]::new($guidBytes)).ToString('B').ToUpperInvariant()

$wixproj = Join-Path $PSScriptRoot 'Aire.Windows.Installer.wixproj'
$outBin = Join-Path $OutputDir 'out'
New-Item -ItemType Directory -Force -Path $outBin | Out-Null

& $Dotnet build $wixproj -c Release `
    "-p:ProductVersion=$ProductVersion" `
    "-p:SetupProductCode=$productCode" `
    "-p:PackageStageDir=$stageDir" `
    "-p:OutputPath=$outBin\" `
    -m:1 -nr:false --nologo

if ($LASTEXITCODE -ne 0) {
    throw "WiX MSI build failed with exit code $LASTEXITCODE"
}

$msiName = "aire-$ProductVersion-x64.msi"
$builtMsi = Get-ChildItem -Path $outBin -Filter '*.msi' | Select-Object -First 1
if (!$builtMsi) {
    throw "No MSI found in $outBin"
}

$finalMsi = Join-Path $OutputDir $msiName
Copy-Item -LiteralPath $builtMsi.FullName -Destination $finalMsi -Force
$hash = (Get-FileHash -LiteralPath $finalMsi -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath "$finalMsi.sha256" -Value "$hash  $msiName" -NoNewline -Encoding Ascii

Write-Host "MSI: $finalMsi"
Write-Host "Size: $((Get-Item $finalMsi).Length) bytes"
Write-Host "SHA-256: $hash"
