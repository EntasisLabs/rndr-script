# Zero-toolchain Windows installer for `rndr-script` (standalone CLI + Grapheme native capability).
# Usage:
#   irm https://raw.githubusercontent.com/EntasisLabs/rndr-script/main/scripts/install.ps1 | iex

$ErrorActionPreference = "Stop"

$Repo = "EntasisLabs/rndr-script"
$Target = "x86_64-pc-windows-msvc"
$Tag = $env:RNDR_SCRIPT_VERSION

if (-not $Tag) {
    $Release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest"
    $Tag = $Release.tag_name
}

if (-not $Tag) {
    throw "Could not resolve latest release tag for $Repo"
}

$Archive = "rndr-script-$Tag-$Target.zip"
$BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("rndr-script-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TmpDir | Out-Null

try {
    $ArchivePath = Join-Path $TmpDir $Archive
    $SumsPath = Join-Path $TmpDir "SHA256SUMS"

    Write-Host "Downloading rndr-script $Tag ($Target)..."
    Invoke-WebRequest -Uri "$BaseUrl/$Archive" -OutFile $ArchivePath
    Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS" -OutFile $SumsPath

    $ExpectedLine = Get-Content $SumsPath | Where-Object { $_ -match ("\s+\*?" + [regex]::Escape($Archive) + "$") } | Select-Object -First 1
    if (-not $ExpectedLine) {
        throw "$Archive not listed in SHA256SUMS"
    }
    $ExpectedSha = ($ExpectedLine -split "\s+")[0].ToLowerInvariant()
    $ActualSha = (Get-FileHash -Path $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($ActualSha -ne $ExpectedSha) {
        throw "SHA-256 mismatch for $Archive (expected $ExpectedSha, got $ActualSha)"
    }
    Write-Host "Verified SHA-256: $ActualSha"

    Expand-Archive -Path $ArchivePath -DestinationPath $TmpDir -Force
    $Extracted = Join-Path $TmpDir "rndr-script-$Tag-$Target"

    $InstallRoot = Join-Path $env:LOCALAPPDATA "rndr-script"
    $BinDir = Join-Path $InstallRoot "bin"
    New-Item -ItemType Directory -Path $BinDir -Force | Out-Null
    Copy-Item (Join-Path $Extracted "bin\rndr-script.exe") (Join-Path $BinDir "rndr-script.exe") -Force

    $CapBase = Join-Path $env:USERPROFILE ".grapheme\capabilities"
    $CapDir = Join-Path $CapBase "rndr-script"
    New-Item -ItemType Directory -Path $CapBase -Force | Out-Null
    if (Test-Path $CapDir) {
        Remove-Item $CapDir -Recurse -Force
    }
    Copy-Item $Extracted $CapDir -Recurse -Force

    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($UserPath -notlike "*$BinDir*") {
        $NewPath = if ($UserPath) { "$UserPath;$BinDir" } else { $BinDir }
        [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
        Write-Host "Added $BinDir to User PATH (restart your terminal to pick it up)."
    }

    Write-Host ""
    Write-Host "Installed rndr-script ${Tag}:"
    Write-Host "  CLI binary:          $BinDir\rndr-script.exe"
    Write-Host "  Grapheme capability: $CapDir"
    Write-Host ""
    Write-Host "Quick start:"
    Write-Host "  rndr-script run main.gr"
    Write-Host "  grapheme rndr-script run main.gr"
}
finally {
    if (Test-Path $TmpDir) {
        Remove-Item $TmpDir -Recurse -Force
    }
}
