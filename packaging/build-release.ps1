# 发版脚本：测试 → 编译 → 打安装包 → 打两个压缩包
#
# 用法（在仓库根目录）：
#   powershell -ExecutionPolicy Bypass -File packaging\build-release.ps1
#   powershell -ExecutionPolicy Bypass -File packaging\build-release.ps1 -SkipTests
#
# 版本号以 Cargo.toml 为准，改版本时先改 Cargo.toml 和 build.rs 那两处，
# 这个脚本只负责按当前版本出包。

param(
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# 版本号
$version = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
Write-Host "版本: $version"

# 先关掉正在跑的程序，否则链接会失败（os error 5）
Get-Process gongshi, CYWH -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 1

$cargo = if (Test-Path "$env:USERPROFILE\.cargo\bin\cargo.exe") {
    "$env:USERPROFILE\.cargo\bin\cargo.exe"
} else {
    "cargo"
}

if (-not $SkipTests) {
    Write-Host "跑测试…"
    & $cargo test
    if ($LASTEXITCODE -ne 0) { throw "测试失败，终止发版" }
}

Write-Host "编译 release…"
& $cargo build --release
if ($LASTEXITCODE -ne 0) { throw "编译失败" }
$exe = "target\release\CYWH.exe"
if (-not (Test-Path $exe)) { throw "没有产出 $exe" }

# 安装包（Inno Setup）
$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if (-not $iscc) {
    Write-Warning "没找到 Inno Setup 的 ISCC.exe，跳过安装包。装一个 Inno Setup 6 再来。"
} else {
    Write-Host "打安装包…"
    & $iscc "/DAppVersion=$version" "packaging\installer.iss" | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "安装包编译失败" }
    if (-not (Test-Path "dist\cywh-install-$version.exe")) { throw "没有产出 dist\cywh-install-$version.exe" }
}

# 便携包：exe + 使用说明
$portableDir = "dist\CYWH-v$version"
if (Test-Path $portableDir) { Remove-Item $portableDir -Recurse -Force }
New-Item -ItemType Directory -Path $portableDir | Out-Null
Copy-Item $exe "$portableDir\CYWH.exe"
Copy-Item "docs\使用说明.txt" "$portableDir\使用说明.txt"

$runtimeZip = "dist\CYWH-v$version.zip"
if (Test-Path $runtimeZip) { Remove-Item $runtimeZip -Force }
Compress-Archive -Path $portableDir -DestinationPath $runtimeZip -CompressionLevel Optimal

# 源码包：源码 + 界面资源 + 文档 + 安装脚本
$srcDir = "dist\CYWH-源码-v$version"
if (Test-Path $srcDir) { Remove-Item $srcDir -Recurse -Force }
New-Item -ItemType Directory -Path $srcDir | Out-Null
Copy-Item Cargo.toml, Cargo.lock, build.rs, README.md, AGENTS.md, CHANGELOG.md, LICENSE -Destination $srcDir
Copy-Item src, ui, docs, packaging -Destination $srcDir -Recurse
Copy-Item "docs\使用说明.txt" "$srcDir\使用说明.txt"

$sourceZip = "dist\CYWH-源码-v$version.zip"
if (Test-Path $sourceZip) { Remove-Item $sourceZip -Force }
Compress-Archive -Path $srcDir -DestinationPath $sourceZip -CompressionLevel Optimal

Write-Host ""
Write-Host "产物："
Get-ChildItem "dist\cywh-install-$version.exe", $runtimeZip, $sourceZip |
    Select-Object Name, @{ n = "大小MB"; e = { [math]::Round($_.Length / 1MB, 2) } } |
    Format-Table -AutoSize | Out-Host

Write-Host "接下来：git commit、git tag v$version、推 main 和标签、发 Release 并上传上面三个文件。"
