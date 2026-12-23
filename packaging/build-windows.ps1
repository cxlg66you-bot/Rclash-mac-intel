param(
    [switch]$DryRun,
    [switch]$Fast,
    [switch]$ZipOnly,
    [switch]$SkipConcord,
    [switch]$RebuildConcord
)

$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$DistDir = Join-Path $RootDir "dist\windows"
$StageDir = Join-Path $DistDir "Rclash"
$ProfileName = if ($Fast) { "release-local" } else { "release" }

function Find-Python {
    $candidates = @(
        @{ Exe = "py"; Args = @("-3") },
        @{ Exe = "python3"; Args = @() },
        @{ Exe = "python"; Args = @() }
    )
    foreach ($c in $candidates) {
        $cmd = Get-Command $c.Exe -ErrorAction SilentlyContinue
        if (-not $cmd) { continue }
        try {
            & $c.Exe @($c.Args + @("--version")) *> $null
            if ($LASTEXITCODE -eq 0) {
                return $c
            }
        } catch {}
    }
    throw "Python 3 not found on PATH (probed 'py -3', 'python3', 'python'). Install Python 3 or set RCLASH_CONCORD_BIN."
}

function Assert-ConcordBuildToolchain {
    if ((Test-Path "C:\Program Files\NASM") -and ($env:PATH -notlike "*C:\Program Files\NASM*")) {
        $env:PATH = "C:\Program Files\NASM;$env:PATH"
    }
    if (-not $env:LIBCLANG_PATH -and (Test-Path "C:\Program Files\LLVM\bin\libclang.dll")) {
        $env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
    }

    if (-not (Get-Command "nasm" -ErrorAction SilentlyContinue)) {
        throw "Concord source build requires NASM on PATH (e.g. 'choco install nasm' or 'winget install NASM.NASM')."
    }
    if (-not (Get-Command "cmake" -ErrorAction SilentlyContinue)) {
        throw "Concord source build requires CMake on PATH (install CMake or Visual Studio C++ Build Tools)."
    }
    if (-not $env:LIBCLANG_PATH -or -not (Test-Path (Join-Path $env:LIBCLANG_PATH "libclang.dll"))) {
        throw "Concord source build requires LLVM libclang.dll; set LIBCLANG_PATH (e.g. 'C:\Program Files\LLVM\bin')."
    }
    if (-not (Get-Command "go" -ErrorAction SilentlyContinue)) {
        Write-Warning "Go toolchain not found on PATH; concord-tsnet (Tailscale) will be skipped unless CONCORD_TSNET_REQUIRED=1."
    } elseif (-not (Get-Command "gcc" -ErrorAction SilentlyContinue)) {
        Write-Warning "MinGW gcc.exe not found on PATH; cgo for concord-tsnet will be skipped unless CONCORD_TSNET_REQUIRED=1."
    }
}

Write-Host "[Rclash Windows] Root: $RootDir (profile: $ProfileName)"
if (-not $DryRun) {
    $CargoArgs = @('build', '--locked', '--profile', $ProfileName, '--manifest-path', (Join-Path $RootDir "Cargo.toml"), '-p', 'rclash_app', '-p', 'rclash_script_runner', '-p', 'rclash_service')
    # Skip the crates.io index update when the dependency cache is already warm.
    $offline = $env:RCLASH_CARGO_OFFLINE
    if ($offline -in @('1', 'true') -or $env:CARGO_NET_OFFLINE -eq 'true') {
        $CargoArgs += '--offline'
        Write-Host "[Rclash Windows] Cargo offline mode enabled (forced)"
    } elseif ($offline -in @('0', 'false')) {
        Write-Host "[Rclash Windows] Cargo offline mode disabled"
    } elseif ((& cargo fetch --locked --offline --manifest-path (Join-Path $RootDir "Cargo.toml") *> $null; $LASTEXITCODE -eq 0)) {
        $CargoArgs += '--offline'
        Write-Host "[Rclash Windows] Cargo offline mode enabled (dependency cache warm)"
    } else {
        Write-Host "[Rclash Windows] Cargo offline mode unavailable; fetching dependencies"
    }
    cargo @CargoArgs
    if ($LASTEXITCODE -ne 0) { throw "Cargo build failed" }
}

if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "sidecar") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "geodb") | Out-Null

Copy-Item (Join-Path $RootDir "assets\brand\Anton-OFL.txt") $StageDir
if (-not $DryRun) {
    $BinOutDir = Join-Path $RootDir "target\$ProfileName"
    Copy-Item (Join-Path $BinOutDir "rclash_app.exe") (Join-Path $StageDir "rclash_app.exe")
    Copy-Item (Join-Path $BinOutDir "rclash_script_runner.exe") (Join-Path $StageDir "rclash_script_runner.exe")
    Copy-Item (Join-Path $BinOutDir "rclash_service.exe") (Join-Path $StageDir "rclash_service.exe")
}

if (-not $DryRun -and -not $SkipConcord) {
    $Py = Find-Python
    $ReleaseCore = Join-Path $RootDir "scripts\release-core.py"
    $NeedSourceBuild = $RebuildConcord.IsPresent
    if (-not $NeedSourceBuild -and -not $env:RCLASH_CONCORD_BIN) {
        & $Py.Exe @($Py.Args + @($ReleaseCore, "--check-prebuilt"))
        if ($LASTEXITCODE -ne 0) {
            $NeedSourceBuild = $true
        }
    }
    if ($NeedSourceBuild) {
        Assert-ConcordBuildToolchain
    }
    $StageArgs = @($ReleaseCore)
    if ($RebuildConcord) { $StageArgs += "--rebuild" }
    $StageArgs += (Join-Path $StageDir "sidecar")
    & $Py.Exe @($Py.Args + $StageArgs)
    if ($LASTEXITCODE -ne 0) { throw "Concord build failed" }
}

if ($env:RCLASH_GEODB_DIR -and (Test-Path $env:RCLASH_GEODB_DIR)) {
    foreach ($f in @("Country.mmdb", "geoip.dat", "geosite.dat", "ASN.mmdb")) {
        $src = Join-Path $env:RCLASH_GEODB_DIR $f
        if (Test-Path $src) {
            Copy-Item $src (Join-Path $StageDir "geodb\$f")
        }
    }
}

if (-not $DryRun) {
    $ZipPath = Join-Path $DistDir "Rclash-windows-x86_64.zip"
    if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
    Compress-Archive -Path "$StageDir\*" -DestinationPath $ZipPath
    $Packages = @($ZipPath)
    if (-not $ZipOnly) {
        $MakeNSIS = Get-Command makensis.exe -ErrorAction SilentlyContinue
        if (-not $MakeNSIS) {
            $MakeNSIS = Get-Command "${env:ProgramFiles(x86)}\NSIS\makensis.exe" -ErrorAction SilentlyContinue
        }
        if (-not $MakeNSIS) { throw "Install NSIS 3 (choco install nsis) or use -ZipOnly." }
        $Metadata = cargo metadata --locked --format-version 1 --no-deps --manifest-path (Join-Path $RootDir "Cargo.toml") | ConvertFrom-Json
        $Version = ($Metadata.packages | Where-Object name -eq "rclash_app").version
        if (-not $Version) { throw "Cannot read rclash_app version" }
        $SetupPath = Join-Path $DistDir "Rclash-windows-x86_64-setup.exe"
        & $MakeNSIS.Source "/DVERSION=$Version" "/DSTAGE_DIR=$StageDir" "/DOUT_PATH=$SetupPath" `
            (Join-Path $RootDir "packaging\windows\rclash.nsi")
        if ($LASTEXITCODE -ne 0) { throw "NSIS installer build failed" }
        $Packages += $SetupPath
    }
    Get-FileHash -Path $Packages -Algorithm SHA256 | ForEach-Object {
        "$($_.Hash.ToLowerInvariant())  $(Split-Path -Leaf $_.Path)"
    } | Set-Content -Encoding ASCII (Join-Path $DistDir "SHA256SUMS.txt")
}

Write-Host "[Rclash Windows] Staged bundle at $StageDir"
