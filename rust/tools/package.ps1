[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$Offline
)

$ErrorActionPreference = 'Stop'
$tools = $PSScriptRoot
$rustRoot = (Resolve-Path (Join-Path $tools '..')).Path
$repoRoot = (Resolve-Path (Join-Path $rustRoot '..')).Path
$target = Join-Path $rustRoot 'target'
$dist = Join-Path $repoRoot 'dist'
$stage = Join-Path ([System.IO.Path]::GetTempPath()) 'westplan-public-package-stage'

function Find-RustTool([string]$name) {
    $command = Get-Command $name -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    $fallback = Join-Path $env:USERPROFILE ".cargo\bin\$name.exe"
    if (Test-Path -LiteralPath $fallback) { return $fallback }
    throw "未找到 $name，请先安装 Rust 工具链。"
}

$cargo = Find-RustTool 'cargo'
$rustc = Find-RustTool 'rustc'

if (-not $SkipBuild) {
    Push-Location $rustRoot
    try {
        $cargoArgs = @('build', '--release', '-p', 'westplan-recorder', '-p', 'speed-compare')
        if ($Offline) { $cargoArgs += '--offline' }
        & $cargo @cargoArgs
        if ($LASTEXITCODE -ne 0) { throw "Cargo 发布构建失败（退出码 $LASTEXITCODE）。" }
    }
    finally {
        Pop-Location
    }
}

$recorderExe = Join-Path $target 'release\westplan-recorder.exe'
$speedExe = Join-Path $target 'release\speed-compare.exe'
foreach ($exe in @($recorderExe, $speedExe)) {
    if (-not (Test-Path -LiteralPath $exe)) { throw "找不到发布可执行文件：$exe" }
}

# Deterministic helper programs used as public demo inputs for the speed tool.
$fixtureDir = Join-Path $target 'fixtures'
New-Item -ItemType Directory -Force -Path $fixtureDir | Out-Null
foreach ($name in @('fast', 'slow')) {
    $source = Join-Path $tools "fixtures\$name.rs"
    $destination = Join-Path $fixtureDir "$name.exe"
    & $rustc -O -C strip=symbols -C panic=abort $source -o $destination
    if ($LASTEXITCODE -ne 0) { throw "编译演示程序 $name 失败。" }
}

function Copy-RecorderFiles([string]$destination) {
    New-Item -ItemType Directory -Force -Path $destination | Out-Null
    Copy-Item -LiteralPath $recorderExe -Destination (Join-Path $destination '西部计划工作记录器.exe') -Force
    Copy-Item -LiteralPath (Join-Path $rustRoot 'demo-data\西部计划工作记录.json') -Destination (Join-Path $destination '西部计划工作记录.json') -Force
    Copy-Item -LiteralPath (Join-Path $rustRoot 'demo-data\西部计划工作记录器.settings.json') -Destination (Join-Path $destination '西部计划工作记录器.settings.json') -Force
    Copy-Item -LiteralPath (Join-Path $rustRoot 'packaging\recorder-使用说明.txt') -Destination (Join-Path $destination '使用说明.txt') -Force
}

function Copy-SpeedFiles([string]$destination) {
    New-Item -ItemType Directory -Force -Path $destination | Out-Null
    Copy-Item -LiteralPath $speedExe -Destination (Join-Path $destination '程序速度对比.exe') -Force
    Copy-Item -LiteralPath (Join-Path $rustRoot 'packaging\speed-使用说明.txt') -Destination (Join-Path $destination '使用说明.txt') -Force
    $examples = Join-Path $destination '示例程序'
    New-Item -ItemType Directory -Force -Path $examples | Out-Null
    foreach ($name in @('fast', 'slow')) {
        Copy-Item -LiteralPath (Join-Path $fixtureDir "$name.exe") -Destination (Join-Path $examples "$name.exe") -Force
    }
}

if (Test-Path -LiteralPath $stage) {
    $expectedStage = Join-Path ([System.IO.Path]::GetTempPath()) 'westplan-public-package-stage'
    $resolvedStage = (Resolve-Path -LiteralPath $stage).Path
    if ($resolvedStage -ne $expectedStage) { throw "拒绝清理非预期临时目录：$resolvedStage" }
    Remove-Item -LiteralPath $resolvedStage -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $dist | Out-Null

# Standalone recorder asset.
$singleRecorder = Join-Path $stage 'recorder'
Copy-RecorderFiles (Join-Path $singleRecorder '西部计划工作记录器')
Copy-Item -LiteralPath (Join-Path $repoRoot 'README.md') -Destination (Join-Path $singleRecorder '使用说明.md') -Force
Copy-Item -LiteralPath (Join-Path $rustRoot 'LICENSE') -Destination (Join-Path $singleRecorder 'LICENSE-Rust.txt') -Force
$recorderZip = Join-Path $dist 'WestPlanRecorder-Rust-Windows-v2.0.0.zip'
if (Test-Path -LiteralPath $recorderZip) { Remove-Item -LiteralPath $recorderZip -Force }
Compress-Archive -Path (Join-Path $singleRecorder '*') -DestinationPath $recorderZip -CompressionLevel Optimal

# Standalone speed-compare asset.
$singleSpeed = Join-Path $stage 'speed'
Copy-SpeedFiles (Join-Path $singleSpeed '程序速度对比')
Copy-Item -LiteralPath (Join-Path $repoRoot 'README.md') -Destination (Join-Path $singleSpeed '使用说明.md') -Force
Copy-Item -LiteralPath (Join-Path $rustRoot 'LICENSE') -Destination (Join-Path $singleSpeed 'LICENSE-Rust.txt') -Force
$speedZip = Join-Path $dist 'SpeedCompare-Rust-Windows-v2.0.0.zip'
if (Test-Path -LiteralPath $speedZip) { Remove-Item -LiteralPath $speedZip -Force }
Compress-Archive -Path (Join-Path $singleSpeed '*') -DestinationPath $speedZip -CompressionLevel Optimal

# Combined toolkit with docs and screenshots.
$toolkit = Join-Path $stage 'toolkit'
Copy-RecorderFiles (Join-Path $toolkit '西部计划工作记录器')
Copy-SpeedFiles (Join-Path $toolkit '程序速度对比')
Copy-Item -LiteralPath (Join-Path $repoRoot 'README.md') -Destination (Join-Path $toolkit '使用说明.md') -Force
Copy-Item -LiteralPath (Join-Path $rustRoot 'LICENSE') -Destination (Join-Path $toolkit 'LICENSE-Rust.txt') -Force
Copy-Item -LiteralPath (Join-Path $repoRoot 'screenshots') -Destination (Join-Path $toolkit 'screenshots') -Recurse -Force
$toolkitZip = Join-Path $dist 'WestPlanToolkit-Rust-Windows-v2.0.0.zip'
if (Test-Path -LiteralPath $toolkitZip) { Remove-Item -LiteralPath $toolkitZip -Force }
Compress-Archive -Path (Join-Path $toolkit '*') -DestinationPath $toolkitZip -CompressionLevel Optimal

if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }

Write-Host 'Rust 发布包已生成到 dist/：'
Get-ChildItem -LiteralPath $dist -Filter '*.zip' | ForEach-Object {
    Write-Host ("  {0}  ({1:N0} bytes)" -f $_.Name, $_.Length)
}
