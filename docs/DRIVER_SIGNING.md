# aire microphone — Driver Build, Test-Signing & WHQL Attestation

The native virtual microphone driver (`AireVirtualMic.sys`) creates a Windows audio capture endpoint named **`aire microphone`** visible in Discord, OBS, Telegram, and browsers — without VB-CABLE.

Audio is pushed from `aire-audio` via a dedicated lock-free background writer thread to `\\.\AireVirtualMic` (`IOCTL_AIRE_VMIC_WRITE_AUDIO`, 48 kHz mono `f32`).

## 1. Build & Test-Sign Locally

Requires Visual Studio 2022 Build Tools (`VCTools`) and WDK `10.0.26100.0`.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File drivers\windows\aire-virtual-mic\Build-Driver.ps1 -TestSign
```

Output is written to `build\driver-<version>\`:
- `AireVirtualMic.sys`
- `AireVirtualMic.inf`
- `airevirtualmic.cat`
- `AireTestDriver.cer` (local self-signed test cert)

## 2. Local Testing on Windows 10/11 (Admin PowerShell)

> **Warning:** `testsigning on` displays a desktop watermark and is blocked by kernel anti-cheats (Vanguard, EAC, Faceit). Revert when done testing.

```powershell
# Enable test-signing and reboot
bcdedit /set testsigning on

# After reboot, trust the local test cert and install the driver
certutil -addstore Root build\driver-0.1.3\AireTestDriver.cer
certutil -addstore TrustedPublisher build\driver-0.1.3\AireTestDriver.cer
pnputil /add-driver build\driver-0.1.3\AireVirtualMic.inf /install

# Revert back to normal Windows mode
bcdedit /set testsigning off
```

## 3. Production Signing (No `testsigning` for End Users)

Windows 10/11 requires Microsoft WHQL / Attestation signing to load a kernel-mode driver on standard user machines:

1. Obtain an **EV Code Signing Certificate** (DigiCert / Sectigo / GlobalSign) and register a **Microsoft Partner Center** hardware developer account.
2. Sign `AireVirtualMic.sys` and `airevirtualmic.cat` with your EV certificate:
   ```powershell
   .\Build-Driver.ps1 -PfxPath C:\secure\ev.pfx -PfxPassword "<pwd>"
   ```
3. Package the driver directory as a `.cab` (`makecab` / DDF) and submit it in **Partner Center → Hardware → Drivers → Attestation Signing**.
4. Download the Microsoft-signed `.sys` + `.cat` bundle from Partner Center and ship it inside `installer\windows\`.
