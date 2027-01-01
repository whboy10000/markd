# Windows 发布打包：校验 EXE（GUI 子系统 + 架构 + 嵌入图标），生成 NSIS 安装程序与 MSI 安装包。
#
# 用法（在仓库根目录或任意目录执行）：
#   ./scripts/package-windows.ps1
#   ./scripts/package-windows.ps1 -Version 2026.12.31 -Arch amd64
#   ./scripts/package-windows.ps1 -Arch arm64
#
# 前置条件：已构建 target\release\markd.exe 与 markd-agent.exe；缺少 NSIS / WiX 时脚本会尝试
# 通过 Chocolatey 安装（仅 CI/管理员环境可用）。
param(
    [string]$Version = $env:MARKD_VERSION,
    [string]$SourceDir = "",
    [string]$Arch = ""
)
$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if ([string]::IsNullOrWhiteSpace($Arch)) {
    if ($env:MARKD_WINDOWS_ARCH) {
        $Arch = $env:MARKD_WINDOWS_ARCH
    } elseif ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq "Arm64") {
        $Arch = "arm64"
    } else {
        $Arch = "amd64"
    }
}
if ($Arch -notin @("amd64", "arm64")) {
    throw "不支持的 Windows 架构：$Arch（可选 amd64 / arm64）"
}
$wixArch = if ($Arch -eq "arm64") { "arm64" } else { "x64" }
$expectedMachine = if ($Arch -eq "arm64") { 0xAA64 } else { 0x8664 }

if ([string]::IsNullOrWhiteSpace($Version)) {
    $m = Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"' |
        Select-Object -First 1
    if (-not $m) { throw "Cargo.toml 中找不到 version" }
    $Version = $m.Matches[0].Groups[1].Value
}
if ([string]::IsNullOrWhiteSpace($SourceDir)) {
    $SourceDir = Join-Path $root "target\release"
}
$exePath = Join-Path $SourceDir "markd.exe"
$agentPath = Join-Path $SourceDir "markd-agent.exe"
if (-not (Test-Path $exePath)) {
    throw "缺少 $exePath，请先执行 cargo build --release --locked -p markd -p markd-ai-agent-bin"
}
if (-not (Test-Path $agentPath)) {
    throw "缺少 $agentPath，请先执行 cargo build --release --locked -p markd -p markd-ai-agent-bin"
}

# ---------------- 校验 EXE ----------------
$exe = [IO.File]::ReadAllBytes($exePath)
# PE 头：e_lfanew(0x3C) → signature(+0) → Machine(+4) → OptionalHeader(+24) → Subsystem(+68)
$peOff = [BitConverter]::ToInt32($exe, 0x3C)
$machine = [BitConverter]::ToUInt16($exe, $peOff + 4)
if ($machine -ne $expectedMachine) {
    throw ("markd.exe 的 PE 架构为 0x{0:X4}，与期望的 {1}（0x{2:X4}）不一致" -f $machine, $Arch, $expectedMachine)
}
$subsystem = [BitConverter]::ToUInt16($exe, $peOff + 24 + 68)
if ($subsystem -ne 2) { throw "markd.exe subsystem=$subsystem (console), expected 2 (GUI)" }
# .ico 里的 PNG 流原样存进 RT_ICON 资源（未压缩），检索字节即可证明图标已嵌入
$enc = [Text.Encoding]::GetEncoding(28591)
$exeS = $enc.GetString($exe)
$icoPath = Join-Path $root "assets\app-icon\icon.ico"
$icoS = $enc.GetString([IO.File]::ReadAllBytes($icoPath))
$sig = $enc.GetString([byte[]](0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A))
$found = 0
$i = $icoS.IndexOf($sig)
while ($i -ge 0) {
    $end = $icoS.IndexOf("IEND", $i)
    if ($end -lt 0) { break }
    $png = $icoS.Substring($i, $end + 8 - $i)   # 含 IEND(4) + CRC(4)
    if ($exeS.Contains($png)) { $found++ }
    $i = $icoS.IndexOf($sig, $i + 1)
}
if ($found -eq 0) { throw "no icon PNG resource found in markd.exe" }
Write-Host "OK: $Arch PE machine, GUI subsystem, $found icon image(s) embedded"

# 暂存 MSI 需要的文件布局。
$stage = Join-Path $root "dist\windows-stage\$Arch"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force (Join-Path $stage "agent") | Out-Null
New-Item -ItemType Directory -Force (Join-Path $stage "licenses\agent") | Out-Null
Copy-Item $exePath (Join-Path $stage "markd.exe") -Force
Copy-Item $agentPath (Join-Path $stage "agent\markd-agent.exe") -Force
Copy-Item (Join-Path $root "THIRD-PARTY-NOTICES") (Join-Path $stage "licenses\THIRD-PARTY-NOTICES") -Force
Copy-Item (Join-Path $root "agent\LICENSE") (Join-Path $stage "licenses\agent\LICENSE") -Force
Copy-Item (Join-Path $root "agent\THIRD-PARTY-NOTICES") (Join-Path $stage "licenses\agent\THIRD-PARTY-NOTICES") -Force
Copy-Item $icoPath (Join-Path $stage "icon.ico") -Force
# WiX 的许可对话框只接受 RTF：把纯文本 LICENSE 转义后包成最小 RTF。
$licenseText = (Get-Content (Join-Path $root "LICENSE") -Raw).Replace('\', '\\').Replace('{', '\{').Replace('}', '\}').Replace("`r", '').Replace("`n", '\par ')
[IO.File]::WriteAllText((Join-Path $stage "license.rtf"), "{\rtf1\ansi $licenseText}")

# ---------------- NSIS 安装程序 ----------------
$makensis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
if (!(Test-Path $makensis)) {
    if (!(Get-Command choco -ErrorAction SilentlyContinue)) {
        throw "找不到 NSIS makensis.exe，且系统未安装 Chocolatey；请手动安装 NSIS 3.x"
    }
    choco install nsis -y --no-progress
    $makensis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
}
if (!(Test-Path $makensis)) { throw "找不到 NSIS makensis.exe，请手动安装 NSIS 3.x" }
$srcPath = (Resolve-Path $SourceDir).Path
$nsiPath = Join-Path $root "packaging\windows\installer.nsi"
$setupExe = Join-Path $root "Markd-$Version-windows-$Arch-setup.exe"
Write-Host "Building Markd-$Version-windows-$Arch-setup.exe (NSIS, $Arch)"
& $makensis "/DVERSION=$Version" "/DARCH=$Arch" "/DSRCDIR=$srcPath" $nsiPath
if ($LASTEXITCODE -ne 0) { throw "makensis failed with exit code $LASTEXITCODE" }
if (!(Test-Path $setupExe)) { throw "未生成 NSIS 安装程序：$setupExe" }

# ---------------- MSI（WiX 3.14） ----------------
# Windows Installer 的 ProductVersion 每段有上限（major/minor ≤ 255、build ≤ 65535），
# Markd 的年份版本 2026 必须映射成 26 才能作为 MSI 版本（显示与升级比较均按 MSI 版本）。
function Convert-MsiVersion([string]$v) {
    $parts = $v.Split('.')
    if ($parts.Count -lt 3 -or $parts.Count -gt 4) {
        throw "MSI 版本号需要 3–4 段数字：$v"
    }
    foreach ($p in $parts) {
        if ($p -notmatch '^\d+$') { throw "MSI 版本号只能包含数字段：$v" }
    }
    $major = [int]$parts[0]
    $minor = [int]$parts[1]
    $build = [int]$parts[2]
    $revision = if ($parts.Count -eq 4) { [int]$parts[3] } else { $null }
    if ($major -ge 2000 -and $major -lt 2256) { $major -= 2000 }
    if ($major -gt 255 -or $minor -gt 255 -or $build -gt 65535) {
        throw "MSI 版本超出 Windows Installer 限制（255.255.65535）：$v"
    }
    if ($null -ne $revision -and $revision -gt 65535) {
        throw "MSI 版本第四段超出限制（65535）：$v"
    }
    if ($null -ne $revision) { return "$major.$minor.$build.$revision" }
    return "$major.$minor.$build"
}
$msiVersion = Convert-MsiVersion $Version

$wixBin = "${env:ProgramFiles(x86)}\WiX Toolset v3.14\bin"
if (!(Test-Path (Join-Path $wixBin "candle.exe")) -or !(Test-Path (Join-Path $wixBin "light.exe"))) {
    if (!(Get-Command choco -ErrorAction SilentlyContinue)) {
        throw "找不到 WiX Toolset 3.14，且系统未安装 Chocolatey；请手动安装 WiX 3.14.1"
    }
    choco install wixtoolset --version=3.14.1 --allow-downgrade -y --no-progress
    $wixBin = "${env:ProgramFiles(x86)}\WiX Toolset v3.14\bin"
}
$candle = Join-Path $wixBin "candle.exe"
$light = Join-Path $wixBin "light.exe"
if (!(Test-Path $candle) -or !(Test-Path $light)) {
    throw "找不到 WiX Toolset 3.14（candle.exe / light.exe）"
}

$wxsPath = Join-Path $root "packaging\windows\installer.wxs"
$wixobj = Join-Path $stage "installer.wixobj"
$msiPath = Join-Path $root "Markd-$Version-windows-$Arch.msi"
Write-Host "Building Markd-$Version-windows-$Arch.msi (WiX $wixArch, ProductVersion $msiVersion)"
& $candle -nologo -ext WixUtilExtension -arch $wixArch "-dVersion=$msiVersion" "-dSource=$stage" -out $wixobj $wxsPath
if ($LASTEXITCODE -ne 0) { throw "candle failed with exit code $LASTEXITCODE" }
& $light -nologo -ext WixUIExtension -ext WixUtilExtension -out $msiPath $wixobj
if ($LASTEXITCODE -ne 0) { throw "light failed with exit code $LASTEXITCODE" }
if (!(Test-Path $msiPath)) { throw "未生成 MSI：$msiPath" }
Write-Host "OK: $setupExe, $msiPath"
