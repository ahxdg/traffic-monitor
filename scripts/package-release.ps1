[CmdletBinding()]
param(
    [string]$OutputDirectory = "dist",
    [string]$Version
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
$cargo = "C:\Users\wenquan\.cargo\bin\cargo.exe"
if (-not (Test-Path -LiteralPath $cargo)) {
    $cargo = "cargo.exe"
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    $versionLine = Get-Content -LiteralPath (Join-Path $repoRoot "Cargo.toml") | Where-Object { $_ -match '^version\s*=\s*"([^"]+)"' } | Select-Object -First 1
    if ($versionLine -notmatch '^version\s*=\s*"([^"]+)"') {
        throw "unable to determine workspace version"
    }
    $Version = $Matches[1]
}
$version = $Version.TrimStart('v')
$workspaceVersionLine = Get-Content -LiteralPath (Join-Path $repoRoot 'Cargo.toml') | Where-Object { $_ -match '^version\s*=\s*"([^"]+)"' } | Select-Object -First 1
if ($workspaceVersionLine -notmatch '^version\s*=\s*"([^"]+)"') { throw 'unable to determine workspace version' }
$workspaceVersion = $Matches[1]
if ($version -ne $workspaceVersion) { throw "package version $version does not match workspace version $workspaceVersion" }
if ([string]::IsNullOrWhiteSpace($version)) {
    throw "version must not be empty"
}
$packageName = "traffic-monitor-$version-windows-x64"
$sourceCommit = (& git -C $repoRoot rev-parse HEAD 2>$null).Trim()
if ($LASTEXITCODE -ne 0 -or $sourceCommit -notmatch '^[0-9a-f]{40}$') { $sourceCommit = 'unknown' }
if ([IO.Path]::IsPathRooted($cargo)) {
    $rustcExecutable = Join-Path (Split-Path -Parent $cargo) 'rustc.exe'
} else {
    $rustcExecutable = 'rustc.exe'
}
$rustcVersion = (& $rustcExecutable --version 2>$null).Trim()
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($rustcVersion)) { $rustcVersion = 'unknown' }
$cargoLockPath = Join-Path $repoRoot 'Cargo.lock'
$cargoLockHash = if (Test-Path -LiteralPath $cargoLockPath -PathType Leaf) { (Get-FileHash -LiteralPath $cargoLockPath -Algorithm SHA256).Hash.ToLowerInvariant() } else { 'unknown' }
if ([IO.Path]::IsPathRooted($OutputDirectory)) {
    $distRoot = [IO.Path]::GetFullPath($OutputDirectory)
} else {
    $distRoot = [IO.Path]::GetFullPath((Join-Path $repoRoot $OutputDirectory))
}
$staging = Join-Path $distRoot $packageName
$archive = Join-Path $distRoot "$packageName.zip"
$checksum = "$archive.sha256"
$manifest = Join-Path $distRoot "$packageName.manifest.json"

& $cargo build --workspace --release
if ($LASTEXITCODE -ne 0) {
    throw "release build failed with exit code $LASTEXITCODE"
}

New-Item -ItemType Directory -Force -Path $staging | Out-Null
Copy-Item -LiteralPath (Join-Path $repoRoot "target\release\traffic-poc01.exe") -Destination $staging -Force
Copy-Item -LiteralPath (Join-Path $repoRoot "target\release\traffic-query.exe") -Destination $staging -Force
Copy-Item -LiteralPath (Join-Path $repoRoot "README.md") -Destination $staging -Force
Copy-Item -LiteralPath (Join-Path $repoRoot "LICENSE") -Destination $staging -Force
Copy-Item -LiteralPath (Join-Path $repoRoot "traffic-monitor.example.json") -Destination $staging -Force
Copy-Item -LiteralPath (Join-Path $repoRoot "scripts\manage-task.ps1") -Destination $staging -Force
Copy-Item -LiteralPath (Join-Path $repoRoot "scripts\install-release.ps1") -Destination $staging -Force
if (Test-Path -LiteralPath $archive) {
    Remove-Item -LiteralPath $archive -Force
}
Compress-Archive -Path (Join-Path $staging "*") -DestinationPath $archive -CompressionLevel Optimal
$hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath $checksum -Value "$hash  $([IO.Path]::GetFileName($archive))"
$manifestObject = [ordered]@{
    schema = 1
    version = $version
    source_commit = $sourceCommit
    rustc = $rustcVersion
    cargo_lock_sha256 = $cargoLockHash
    platform = 'windows-x64'
    archive = [IO.Path]::GetFileName($archive)
    sha256 = $hash
    files = @(Get-ChildItem -LiteralPath $staging -File | Sort-Object Name | ForEach-Object { $_.Name })
}
$manifestObject | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath $manifest
Write-Output "created $archive"
Write-Output "created $checksum"
Write-Output "created $manifest"
