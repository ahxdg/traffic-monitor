[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = 'High')]
param(
    [ValidateSet('install', 'uninstall')]
    [string]$Action = 'install',
    [string]$SourceDirectory = $PSScriptRoot,
    [string]$InstallDirectory = (Join-Path $env:ProgramData 'traffic-monitor'),
    [switch]$RemoveData,
    [string]$TaskName = 'TrafficMonitor',
    [switch]$NoStart
)

$ErrorActionPreference = 'Stop'
$source = [IO.Path]::GetFullPath($SourceDirectory)
$destination = [IO.Path]::GetFullPath($InstallDirectory)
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
        if ($PSCmdlet.ShouldProcess($destination, 'Install traffic-monitor release')) {
            New-Item -ItemType Directory -Force -Path $destination | Out-Null
            Copy-Item -LiteralPath (Join-Path $source 'traffic-poc01.exe') -Destination $destination -Force
            Copy-Item -LiteralPath (Join-Path $source 'traffic-query.exe') -Destination $destination -Force
            Copy-Item -LiteralPath (Join-Path $source 'manage-task.ps1') -Destination $destination -Force
            if (-not (Test-Path -LiteralPath $config)) {
                Copy-Item -LiteralPath (Join-Path $source 'traffic-monitor.example.json') -Destination $config
            }
            Invoke-TaskScript -TaskAction install
            Write-Output "installed traffic-monitor to $destination"
        }
    }
    'uninstall' {
        if (Test-Path -LiteralPath $taskScript -PathType Leaf) {
            if ($PSCmdlet.ShouldProcess('TrafficMonitor', 'Uninstall scheduled task')) {
                Invoke-TaskScript -TaskAction uninstall
            }
        }
        if ($RemoveData -and $PSCmdlet.ShouldProcess($destination, 'Remove traffic-monitor installation and data')) {
            Remove-Item -LiteralPath $destination -Recurse -Force
        } elseif ($PSCmdlet.ShouldProcess($destination, 'Remove traffic-monitor binaries')) {
            foreach ($file in @('traffic-poc01.exe', 'traffic-query.exe', 'manage-task.ps1')) {
                $path = Join-Path $destination $file
                if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
            }
        }
        Write-Output "uninstalled traffic-monitor from $destination"
    }
}
