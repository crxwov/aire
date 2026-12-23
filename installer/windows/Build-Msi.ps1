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

# Convert LICENSE (GPL-3.0) to RTF for WiX EULA dialog
$rawLicense = Get-Content -LiteralPath $licensePath -Raw -Encoding UTF8
$escaped = $rawLicense.Replace('\', '\\').Replace('{', '\{').Replace('}', '\}') -replace "\r?\n", "\par`r`n"
$rtf = "{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\fswiss\fcharset0 Segoe UI;}}\fs18 $escaped}"
Set-Content -LiteralPath (Join-Path $stageDir 'License.rtf') -Value $rtf -Encoding Ascii

# Generate minimal aire. WiX branding bitmaps (Banner.bmp 493x58, Dialog.bmp 493x312)
Add-Type -AssemblyName System.Drawing
$pngIcon = [System.Drawing.Image]::FromFile((Join-Path $repoRoot 'assets\icons\aire.png'))

$banner = New-Object System.Drawing.Bitmap(493, 58)
$bg = [System.Drawing.Graphics]::FromImage($banner)
$bg.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$bg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$bg.Clear([System.Drawing.Color]::White)
$linePen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(225, 225, 225), 1)
$bg.DrawLine($linePen, 0, 57, 493, 57)
$bg.DrawImage($pngIcon, 444, 10, 38, 38)
$banner.Save((Join-Path $stageDir 'Banner.bmp'), [System.Drawing.Imaging.ImageFormat]::Bmp)
$bg.Dispose()
$banner.Dispose()

$dialog = New-Object System.Drawing.Bitmap(493, 312)
$dg = [System.Drawing.Graphics]::FromImage($dialog)
$dg.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$dg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$dg.Clear([System.Drawing.Color]::White)
$sideBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(246, 246, 246))
$dg.FillRectangle($sideBrush, 0, 0, 164, 312)
$dg.DrawLine($linePen, 164, 0, 164, 312)
$dg.DrawImage($pngIcon, 44, 88, 76, 76)
$titleFont = New-Object System.Drawing.Font('Segoe UI', 20, [System.Drawing.FontStyle]::Bold)
$subFont = New-Object System.Drawing.Font('Segoe UI', 9, [System.Drawing.FontStyle]::Regular)
$fgBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(20, 20, 20))
$mutedBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(133, 133, 133))
$redBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 59, 48))
$dg.DrawString('aire', $titleFont, $fgBrush, 52, 174)
$dg.FillEllipse($redBrush, 108, 196, 7, 7)
$dg.DrawString('by deytt.', $subFont, $mutedBrush, 56, 210)
$dialog.Save((Join-Path $stageDir 'Dialog.bmp'), [System.Drawing.Imaging.ImageFormat]::Bmp)
$dg.Dispose()
$dialog.Dispose()
$pngIcon.Dispose()
$linePen.Dispose()
$sideBrush.Dispose()
$titleFont.Dispose()
$subFont.Dispose()
$fgBrush.Dispose()
$mutedBrush.Dispose()
$redBrush.Dispose()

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
