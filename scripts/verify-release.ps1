[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$ArchivePath
)

$ErrorActionPreference = 'Stop'
$checksumPath = "$ArchivePath.sha256"
if (-not (Test-Path -LiteralPath $checksumPath -PathType Leaf)) {
    throw "release checksum not found: $checksumPath"
}
$expectedHash = ((Get-Content -LiteralPath $checksumPath -Raw).Trim() -split "\s+")[0].ToLowerInvariant()
$actualHash = (Get-FileHash -LiteralPath $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
if ($expectedHash -ne $actualHash) {
    throw "release checksum mismatch: expected $expectedHash, got $actualHash"
}
$manifestPath = Join-Path (Split-Path -Parent $ArchivePath) "$([IO.Path]::GetFileNameWithoutExtension($ArchivePath)).manifest.json"
if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
    throw "release manifest not found: $manifestPath"
}
$manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
if ($manifest.archive -ne [IO.Path]::GetFileName($ArchivePath)) {
    throw "release manifest archive mismatch"
}
if ($manifest.sha256.ToLowerInvariant() -ne $actualHash) {
    throw "release manifest checksum mismatch"
}
if ($manifest.schema -ne 1 -or [string]::IsNullOrWhiteSpace($manifest.version) -or $manifest.platform -ne 'windows-x64' -or ($manifest.source_commit -notmatch '^(unknown|[0-9a-f]{40})$') -or [string]::IsNullOrWhiteSpace($manifest.rustc) -or ($manifest.cargo_lock_sha256 -notmatch '^(unknown|[0-9a-f]{64})$')) {
    throw "release manifest metadata is invalid"
}
if (-not (Test-Path -LiteralPath $ArchivePath -PathType Leaf)) {
    throw "release archive not found: $ArchivePath"
}

$entries = @(tar -tf $ArchivePath)
if ($LASTEXITCODE -ne 0) {
    throw "unable to list release archive: $ArchivePath"
}
$required = @(
    'LICENSE',
    'README.md',
    'manage-task.ps1',
    'install-release.ps1',
    'traffic-monitor.example.json',
    'traffic-poc01.exe',
    'traffic-query.exe'
)
$missing = @($required | Where-Object { $_ -notin $entries })
if ($missing.Count -gt 0) {
    throw "release archive is missing: $($missing -join ', ')"
}
$manifestFiles = @($manifest.files | ForEach-Object { [string]$_ })
if ($manifestFiles.Count -eq 0) {
    throw "release manifest file list is empty"
}
$missingManifestFiles = @($manifestFiles | Where-Object { $_ -notin $entries })
if ($missingManifestFiles.Count -gt 0) {
    throw "manifest files are missing from archive: $($missingManifestFiles -join ', ')"
}
if ($manifestFiles.Count -ne $entries.Count) {
    throw "manifest file count mismatch: manifest=$($manifestFiles.Count), archive=$($entries.Count)"
}
Write-Output "verified release archive $ArchivePath"