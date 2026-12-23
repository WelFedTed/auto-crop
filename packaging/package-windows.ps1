# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 Auto Crop contributors

# Assembles the Windows release files from the release build and tests that one file on its own
# (decision B24: this replaces the packaging and smoke-test steps of package-windows.yml). Build
# first (docs/packaging.md), then run it from the repository root in PowerShell 7. It writes under
# target\package-local\ (the app itself may also stage its decode worker under %LOCALAPPDATA%),
# renames the static native prefix away while testing and then back, and starts the app for ten
# seconds, so a window appears: do not close it. Nothing is published.
$ErrorActionPreference = 'Stop'
$root = (Get-Location).Path
if (-not (Test-Path (Join-Path $root 'Cargo.toml'))) { throw 'run from the repository root' }

$ver = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $ver) { throw 'workspace version not found' }

# 1. Assemble the release files in a fresh folder under target\ (ignored by Git).
$work = Join-Path $root "target\package-local\$([DateTime]::Now.ToString('yyyyMMdd-HHmmss'))"
$dist = Join-Path $work 'dist'
$alone = Join-Path $work 'alone'
$fx = Join-Path $work 'fixtures'
$out = Join-Path $work 'smoke-out'
foreach ($d in $dist, $alone, $fx, $out) { New-Item -ItemType Directory -Force -Path $d | Out-Null }

$exe = Join-Path $dist 'auto-crop.exe'
Copy-Item 'target\release\AutoCrop.exe' -Destination $exe
# Keep the PDB of this build, outside target\ (which gets cleaned) and never shipped: crash reports
# carry module + offset, looked up with it (B26, docs/dev/crash-reports.md).
$sym = Join-Path $root "symbols\$ver"
New-Item -ItemType Directory -Force -Path $sym | Out-Null
Copy-Item 'target\release\AutoCrop.pdb' -Destination (Join-Path $sym 'AutoCrop.pdb')
Copy-Item 'target\release\AutoCrop.exe' -Destination (Join-Path $sym 'auto-crop.exe')
Write-Host "kept the PDB in $sym"
$bytes = [System.Text.Encoding]::Latin1.GetString([System.IO.File]::ReadAllBytes($exe))
foreach ($s in 'AUTOCROP_ESCAPE', 'AUTOCROP-FAULT:', 'AUTO_CROP_TEST_CRASH') { if ($bytes.Contains($s)) { throw "the executable contains $s" } }
Write-Host 'no test hooks in the executable'
# The smoke test below cannot show a missing runtime DLL (this PC has them all); the import table can.
cargo xtask check-native --binary $exe
if ($LASTEXITCODE -ne 0) { throw 'check-native --binary failed (see above)' }
Copy-Item THIRD_PARTY_NOTICES.md -Destination (Join-Path $dist 'THIRD_PARTY_NOTICES.md')
$hash = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
$notices = (Get-FileHash (Join-Path $dist 'THIRD_PARTY_NOTICES.md') -Algorithm SHA256).Hash.ToLower()
[System.IO.File]::WriteAllText((Join-Path $dist 'SHA256SUMS'), "$hash  auto-crop.exe`n$notices  THIRD_PARTY_NOTICES.md`n")
Write-Host "version $ver, $((Get-Item $exe).Length) bytes, sha256 $hash"

# 2. Fixtures: a committed AVIF and the HEIC of the pinned libheif archive.
Copy-Item 'crates\codecs\tests\fixtures\heif\gradient-444-48x32.avif' -Destination $fx
$heic = Get-ChildItem -Path 'target\native' -Recurse -Filter 'rainbow-451x461.heic' -File | Select-Object -First 1
if (-not $heic) { throw 'rainbow-451x461.heic not found in the libheif archive' }
Copy-Item $heic.FullName -Destination $fx

# 3. The executable ALONE: build tree moved away, PATH reduced to System32.
Copy-Item $exe -Destination $alone
if ((Get-ChildItem $alone -File).Count -ne 1) { throw 'more than one file beside the executable' }
$native = Join-Path $root 'target\native'
$savedPath = $env:PATH
Rename-Item -Path (Join-Path $native 'prefix-static') -NewName 'prefix-static.moved-away'
try {
    $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
    foreach ($v in 'LIBHEIF_PLUGIN_PATH', 'AUTOCROP_NATIVE_PREFIX', 'AUTOCROP_HEIF_STATIC', 'LD_LIBRARY_PATH') { Remove-Item "Env:$v" -ErrorAction SilentlyContinue }
    $env:AUTO_CROP_HOME = Join-Path $work 'app-home'
    Set-Location $alone
    $cli = Join-Path $alone 'auto-crop.exe'

    function Invoke-Decode([string]$file, [string]$tag, [string]$mode) {
        $o = Join-Path $out "$tag.jpg"
        $env:AUTOCROP_DECODE = $mode
        $text = (& $cli dev-pipeline $file --json --out $o 2>&1 | Out-String)
        $code = $LASTEXITCODE
        Remove-Item Env:AUTOCROP_DECODE
        [pscustomobject]@{ Code = $code; Text = $text.Trim(); Out = $o }
    }

    $doctor = (& $cli doctor 2>&1 | Out-String)
    Write-Host $doctor
    if ($doctor -notmatch '(?m)^heif: +built in; libheif .*HEVC found, AV1 found') { throw 'doctor does not report libheif with HEVC and AV1' }
    if ($doctor -notmatch '(?m)^worker: .*auto-crop\.exe.*HEIC and AVIF decode there') { throw 'doctor does not say the executable is its own worker' }
    if ($doctor -notmatch '(?m)^sandbox: +(\S.*) \[([a-z-]+)\]\s*$') { throw 'doctor prints no sandbox level' }
    $level = $Matches[1]; $tier = $Matches[2]
    if ($tier -eq 'none') { throw "the worker reports no sandbox: $level" }
    if ($doctor -notmatch 'checked from inside the worker: file=denied') { throw 'the worker did not see its file access denied' }
    if ($doctor -notmatch 'spawn=denied') { throw 'the worker could start a process' }
    $wv = (& $cli --decode-worker --version | Out-String).Trim()
    Write-Host $wv
    if ($wv -notmatch 'escape-tests=off') { throw 'the shipped worker has the escape-tests feature' }

    foreach ($mode in 'worker', 'auto') {
        foreach ($case in @(
                @{ Name = 'AVIF'; File = 'gradient-444-48x32.avif'; Size = '"source":\[48,32\]' },
                @{ Name = 'HEIC'; File = 'rainbow-451x461.heic'; Size = '"source":\[451,461\]' })) {
            $r = Invoke-Decode (Join-Path $fx $case.File) "$($case.Name)-$mode" $mode
            if ($r.Code -ne 0 -or $r.Text -notmatch $case.Size) { throw "the $($case.Name) did not decode ($mode): exit $($r.Code): $($r.Text)" }
            if (-not (Test-Path $r.Out) -or (Get-Item $r.Out).Length -eq 0) { throw "no output file for the $($case.Name) ($mode)" }
            if ($r.Text -match 'Sandbox level: none') { throw "decoded without the sandbox ($mode)" }
            Write-Host "$($case.Name) ($mode): decoded, $((Get-Item $r.Out).Length) byte output"
        }
    }

    # The app starts from the lone file. This does not test the window.
    $p = Start-Process -FilePath $cli -WorkingDirectory $alone -PassThru
    Start-Sleep -Seconds 10
    if ($p.HasExited) { throw "auto-crop.exe exited with code $($p.ExitCode) within 10 seconds" }
    Write-Host "the app is still running after 10 seconds (pid $($p.Id)); stopping it"
    Stop-Process -Id $p.Id -Force
}
finally {
    Set-Location $root
    $env:PATH = $savedPath
    Remove-Item Env:AUTO_CROP_HOME -ErrorAction SilentlyContinue
    $moved = Join-Path $native 'prefix-static.moved-away'
    if (Test-Path $moved) { Rename-Item -Path $moved -NewName 'prefix-static' }
}
Write-Host "SMOKE TEST PASSED. Release files: $dist"
