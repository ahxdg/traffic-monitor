[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = 'High')]
param(
    [ValidateSet('install', 'uninstall')]
    [string]$Action = 'install',
    [string]$SourceDirectory,
    [string]$InstallDirectory = (Join-Path $env:ProgramData 'traffic-monitor'),
    [switch]$RemoveData,
    [string]$TaskName = 'TrafficMonitor',
    [switch]$NoStart,
    [switch]$SkipTask
)

$ErrorActionPreference = 'Stop'
if ([string]::IsNullOrWhiteSpace($SourceDirectory)) { $SourceDirectory = $PSScriptRoot }
$source = [IO.Path]::GetFullPath($SourceDirectory)
$destination = [IO.Path]::GetFullPath($InstallDirectory)
$destinationExisted = Test-Path -LiteralPath $destination -PathType Container
$collector = Join-Path $destination 'traffic-poc01.exe'
$config = Join-Path $destination 'traffic-monitor.json'
$taskScript = Join-Path $destination 'manage-task.ps1'

function Invoke-TaskScript {
    param([string]$TaskAction)
    $arguments = @(
        '-NoProfile',
        '-ExecutionPolicy', 'Bypass',
        '-File', $taskScript,
        '-Action', $TaskAction,
        '-TaskName', $TaskName,
        '-ExecutablePath', $collector,
        '-ConfigPath', $config
    )
    if ($NoStart) { $arguments += '-NoStart' }
    & powershell.exe @arguments
    if ($LASTEXITCODE -ne 0 -and $TaskAction -ne 'uninstall') {
        throw "scheduled task operation failed with exit code $LASTEXITCODE"
    }
}

switch ($Action) {
    'install' {
        foreach ($file in @('traffic-poc01.exe', 'traffic-query.exe', 'manage-task.ps1', 'traffic-monitor.example.json')) {
            if (-not (Test-Path -LiteralPath (Join-Path $source $file) -PathType Leaf)) {
                throw "release file not found: $(Join-Path $source $file)"
            }
        }
        if (-not $WhatIfPreference) {
            $sourceCollector = Join-Path $source 'traffic-poc01.exe'
            $sourceConfig = Join-Path $source 'traffic-monitor.example.json'
            & $sourceCollector --validate-config --config=$sourceConfig
            if ($LASTEXITCODE -ne 0) { throw "source configuration validation failed with exit code $LASTEXITCODE" }
            if (Test-Path -LiteralPath $config -PathType Leaf) {
                & $sourceCollector --validate-config --config=$config
                if ($LASTEXITCODE -ne 0) { throw "configuration validation failed with exit code $LASTEXITCODE" }
            }
            try {
                New-Item -ItemType Directory -Force -Path $destination | Out-Null
                Copy-Item -LiteralPath (Join-Path $source 'traffic-poc01.exe') -Destination $destination -Force
                Copy-Item -LiteralPath (Join-Path $source 'traffic-query.exe') -Destination $destination -Force
                Copy-Item -LiteralPath (Join-Path $source 'manage-task.ps1') -Destination $destination -Force
                if (-not (Test-Path -LiteralPath $config)) {
                    Copy-Item -LiteralPath (Join-Path $source 'traffic-monitor.example.json') -Destination $config
                }
                & $collector --validate-config --config=$config
                if ($LASTEXITCODE -ne 0) { throw "configuration validation failed with exit code $LASTEXITCODE" }
                if (-not $SkipTask) { Invoke-TaskScript -TaskAction install }
                Write-Output "installed traffic-monitor to $destination"
            } catch {
                if (-not $destinationExisted -and (Test-Path -LiteralPath $destination)) {
                    Remove-Item -LiteralPath $destination -Recurse -Force
                }
                throw
            }
        }
    }
    'uninstall' {
        if (Test-Path -LiteralPath $taskScript -PathType Leaf) {
            if (-not $SkipTask -and -not $WhatIfPreference) {
                Invoke-TaskScript -TaskAction uninstall
            }
        }
        if ($RemoveData -and -not $WhatIfPreference) {
            Remove-Item -LiteralPath $destination -Recurse -Force
        } elseif (-not $WhatIfPreference) {
            foreach ($file in @('traffic-poc01.exe', 'traffic-query.exe', 'manage-task.ps1')) {
                $path = Join-Path $destination $file
                if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
            }
        }
        Write-Output "uninstalled traffic-monitor from $destination"
    }
}
