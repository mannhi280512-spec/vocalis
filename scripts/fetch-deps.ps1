# Tải Vosk runtime (win64) và 2 model Vosk small (vi + en) cho môi trường phát triển.
# Chạy từ thư mục gốc repo: powershell -ExecutionPolicy Bypass -File .\scripts\fetch-deps.ps1

param(
    [string]$ModelsDir = "",
    [switch]$Force
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$RepoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($ModelsDir)) {
    $ModelsDir = Join-Path $RepoRoot "models"
}

$VoskDest = Join-Path $RepoRoot "third_party\vosk"
$VoskModelsDir = Join-Path $ModelsDir "vosk"
$CacheDir = Join-Path $RepoRoot "third_party\.cache"

New-Item -ItemType Directory -Path $VoskDest -Force | Out-Null
New-Item -ItemType Directory -Path $VoskModelsDir -Force | Out-Null
New-Item -ItemType Directory -Path $CacheDir -Force | Out-Null

$Items = @(
    @{
        Name       = "vosk-win64-0.3.45"
        ZipName    = "vosk-win64-0.3.45.zip"
        Url        = "https://github.com/alphacep/vosk-api/releases/download/v0.3.45/vosk-win64-0.3.45.zip"
        Sha256     = "f1dcc9cca460630f81ea8f71794f69c80bed6556d2a4e6237b5785e1d2dff34b"
        TargetDir  = $VoskDest
        FlattenTop = $true
    },
    @{
        Name       = "vosk-model-small-vn-0.4"
        ZipName    = "vosk-model-small-vn-0.4.zip"
        Url        = "https://alphacephei.com/vosk/models/vosk-model-small-vn-0.4.zip"
        Sha256     = "efe5c8494212110471a79befc48c79da679e5b1fc52a4ffb500222ff86d622e5"
        TargetDir  = $VoskModelsDir
        FlattenTop = $false
    },
    @{
        Name       = "vosk-model-small-en-us-0.15"
        ZipName    = "vosk-model-small-en-us-0.15.zip"
        Url        = "https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip"
        Sha256     = "30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498"
        TargetDir  = $VoskModelsDir
        FlattenTop = $false
    }
)

foreach ($Item in $Items) {
    $ZipPath = Join-Path $CacheDir $Item.ZipName
    $NeedsDownload = $Force -or -not (Test-Path $ZipPath)

    if ($NeedsDownload) {
        Write-Host "Downloading $($Item.Name) from $($Item.Url) ..."
        Invoke-WebRequest -Uri $Item.Url -OutFile $ZipPath -UseBasicParsing
    } else {
        Write-Host "Using cached $($Item.ZipName)"
    }

    $FileInfo = Get-Item $ZipPath
    $Hash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    Write-Host ("  size_bytes = {0}" -f $FileInfo.Length)
    Write-Host ("  sha256     = {0}" -f $Hash)

    if ($Item.Sha256 -ne "TBD" -and $Hash -ne $Item.Sha256.ToLowerInvariant()) {
        throw "SHA-256 mismatch for $($Item.Name)! Expected $($Item.Sha256), got $Hash"
    }

    if ($Item.FlattenTop) {
        $TmpExtract = Join-Path $CacheDir ("extract_" + $Item.Name)
        if (Test-Path $TmpExtract) { Remove-Item -Recurse -Force $TmpExtract }
        Expand-Archive -Path $ZipPath -DestinationPath $TmpExtract -Force
        $SubDirs = Get-ChildItem -Path $TmpExtract -Directory
        $SourceDir = if ($SubDirs.Count -eq 1) { $SubDirs[0].FullName } else { $TmpExtract }
        Copy-Item -Path (Join-Path $SourceDir "*") -Destination $Item.TargetDir -Recurse -Force
        Remove-Item -Recurse -Force $TmpExtract
    } else {
        $ExpectedDir = Join-Path $Item.TargetDir $Item.Name
        if ($Force -or -not (Test-Path $ExpectedDir)) {
            Write-Host "Extracting $($Item.Name) to $($Item.TargetDir) ..."
            Expand-Archive -Path $ZipPath -DestinationPath $Item.TargetDir -Force
        } else {
            Write-Host "Already extracted: $ExpectedDir"
        }
    }
}

Write-Host "`nDone. Files in third_party\vosk:"
Get-ChildItem -Path $VoskDest | Select-Object Name, Length | Format-Table -AutoSize
