param(
    [string]$Version = '0.1.4',
    [string]$WdkVersion = '10.0.26100.0',
    [switch]$TestSign,
    [string]$PfxPath = '',
    [string]$PfxPassword = '',
    [string]$CertThumbprint = ''
)

$ErrorActionPreference = 'Stop'
$driverRoot = $PSScriptRoot
$repoRoot = (Resolve-Path (Join-Path $driverRoot '..\..\..')).Path
$outDir = Join-Path $repoRoot "build\driver-$Version"
$objDir = Join-Path $outDir 'obj'
New-Item -ItemType Directory -Force -Path $objDir | Out-Null

# Locate MSVC Build Tools
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (!(Test-Path $vswhere)) { throw 'vswhere.exe not found.' }
$vsPath = & $vswhere -latest -products * -requires Microsoft.Component.MSBuild -property installationPath
if (!$vsPath) { throw 'Visual Studio Build Tools not found.' }
$msvcDir = Get-ChildItem (Join-Path $vsPath 'VC\Tools\MSVC') -Directory | Sort-Object Name -Descending | Select-Object -First 1
if (!$msvcDir) { throw 'MSVC toolchain not found.' }
$cl = Join-Path $msvcDir.FullName 'bin\Hostx64\x64\cl.exe'
$link = Join-Path $msvcDir.FullName 'bin\Hostx64\x64\link.exe'

$wdkRoot = "C:\Program Files (x86)\Windows Kits\10"
$incKm = Join-Path $wdkRoot "Include\$WdkVersion\km"
$incShared = Join-Path $wdkRoot "Include\$WdkVersion\shared"
$incCrt = Join-Path $wdkRoot "Include\$WdkVersion\km\crt"
$libKm = Join-Path $wdkRoot "Lib\$WdkVersion\km\x64"
$inf2cat = Join-Path $wdkRoot "bin\$WdkVersion\x86\Inf2Cat.exe"
$signtool = Join-Path $wdkRoot "bin\$WdkVersion\x64\signtool.exe"

foreach ($p in @($cl, $link, $incKm, $incShared, $libKm, $inf2cat, $signtool)) {
    if (!(Test-Path $p)) { throw "Missing build dependency: $p" }
}

$sources = @(
    'src\ring_buffer.cpp',
    'src\miniport_wave.cpp',
    'src\miniport_topo.cpp',
    'src\driver.cpp'
)

$objs = @()
foreach ($rel in $sources) {
    $src = Join-Path $driverRoot $rel
    $name = [IO.Path]::GetFileNameWithoutExtension($rel)
    $obj = Join-Path $objDir "$name.obj"
    Write-Host "Compiling $rel..."
    & $cl /nologo /c /kernel /GS /W4 /WX- /O2 /Oi /Zi /EHsc- /GR- /std:c++14 `
        /D _WIN64 /D _AMD64_ /D AMD64 /D NDEBUG /D POOL_NX_OPTIN=1 `
        /I "$incKm" /I "$incShared" /I "$incCrt" /I "$driverRoot\shared" /I "$driverRoot\src" `
        /Fo"$obj" /Fd"$objDir\vc.pdb" "$src"
    if ($LASTEXITCODE -ne 0) { throw "Compilation failed for $rel" }
    $objs += $obj
}

$sysPath = Join-Path $outDir 'AireVirtualMic.sys'
$pdbPath = Join-Path $outDir 'AireVirtualMic.pdb'
Write-Host "Linking AireVirtualMic.sys..."
& $link /nologo /DRIVER /SUBSYSTEM:NATIVE,10.00 /MACHINE:X64 /OPT:REF /OPT:ICF `
    /INTEGRITYCHECK /ENTRY:DriverEntry "/MERGE:_TEXT=.text;_PAGE=PAGE" `
    /LIBPATH:"$libKm" `
    portcls.lib ksguid.lib ntoskrnl.lib hal.lib wdmsec.lib libcntpr.lib BufferOverflowFastFailK.lib `
    /OUT:"$sysPath" /PDB:"$pdbPath" $objs
if ($LASTEXITCODE -ne 0) { throw 'Linking failed for AireVirtualMic.sys' }

# Copy INF into package output dir
$infPath = Join-Path $outDir 'AireVirtualMic.inf'
Copy-Item -LiteralPath (Join-Path $driverRoot 'AireVirtualMic.inf') -Destination $infPath -Force

# Generate catalog via Inf2Cat
Write-Host "Generating airevirtualmic.cat..."
& $inf2cat /driver:"$outDir" /os:10_VB_X64 /uselocaltime
if ($LASTEXITCODE -ne 0) { throw 'Inf2Cat failed.' }
$catPath = Join-Path $outDir 'airevirtualmic.cat'

if ($TestSign) {
    $subject = 'CN=aire. Test Driver'
    $cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert |
        Where-Object { $_.Subject -eq $subject -and $_.NotAfter -gt (Get-Date) } |
        Sort-Object NotAfter -Descending | Select-Object -First 1
    if (!$cert) {
        $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject `
            -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddYears(3)
        Write-Host "Created local test-signing cert: $($cert.Thumbprint)"
    }
    Export-Certificate -Cert $cert -FilePath (Join-Path $outDir 'AireTestDriver.cer') -Force | Out-Null
    & $signtool sign /v /sha1 $cert.Thumbprint /fd SHA256 "$sysPath" "$catPath"
    if ($LASTEXITCODE -ne 0) { throw 'Test signing failed.' }
    Write-Host "Test-signed with local self-signed cert (requires 'bcdedit /set testsigning on' to load)."
} elseif ($PfxPath) {
    $argsSign = @('sign', '/v', '/f', $PfxPath, '/fd', 'SHA256', '/tr', 'http://timestamp.digicert.com', '/td', 'SHA256')
    if ($PfxPassword) { $argsSign += @('/p', $PfxPassword) }
    $argsSign += @($sysPath, $catPath)
    & $signtool @argsSign
    if ($LASTEXITCODE -ne 0) { throw 'EV PFX signing failed.' }
} elseif ($CertThumbprint) {
    & $signtool sign /v /sha1 $CertThumbprint /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 "$sysPath" "$catPath"
    if ($LASTEXITCODE -ne 0) { throw 'Cert thumbprint signing failed.' }
}

foreach ($f in @($sysPath, $catPath, $infPath)) {
    $h = (Get-FileHash -LiteralPath $f -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$f.sha256" -Value "$h  $([IO.Path]::GetFileName($f))" -NoNewline -Encoding Ascii
    Write-Host "OK: $([IO.Path]::GetFileName($f)) ($((Get-Item $f).Length) bytes) sha256=$h"
}
