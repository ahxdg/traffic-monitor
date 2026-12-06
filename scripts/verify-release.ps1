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
Write-Output "verified release archive $ArchivePath"