[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = 'High')]
param(
    [ValidateSet('install', 'uninstall', 'start', 'stop', 'status')]
    [string]$Action = 'status',
    [string]$TaskName = 'TrafficMonitor',
    [string]$ExecutablePath,
    [string]$ConfigPath,
    [switch]$NoStart
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($ExecutablePath)) {
    $ExecutablePath = Join-Path $repoRoot 'target\release\traffic-poc01.exe'
}
if ([string]::IsNullOrWhiteSpace($ConfigPath)) {
    $ConfigPath = Join-Path $repoRoot 'traffic-monitor.json'
}

$taskCommand = $null
if ($Action -eq 'install') {
    $exe = [IO.Path]::GetFullPath($ExecutablePath)
    $config = [IO.Path]::GetFullPath($ConfigPath)
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw "collector executable not found: $exe"
    }
    if (-not (Test-Path -LiteralPath $config -PathType Leaf)) {
        throw "configuration file not found: $config"
    }
    $taskCommand = '"{0}" --config="{1}"' -f $exe, $config
}

function Invoke-Schtasks {
    param([string[]]$Arguments)
    & schtasks.exe @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "schtasks.exe failed with exit code $LASTEXITCODE"
    }
}

switch ($Action) {
    'install' {
        if ($PSCmdlet.ShouldProcess($TaskName, 'Create logon scheduled task')) {
            Invoke-Schtasks @('/Create', '/TN', $TaskName, '/TR', $taskCommand, '/SC', 'ONLOGON', '/F')
            Write-Output "installed scheduled task $TaskName"
            if (-not $NoStart) {
                Invoke-Schtasks @('/Run', '/TN', $TaskName)
                Write-Output "started scheduled task $TaskName"
            }
        }
    }
    'uninstall' {
        if ($PSCmdlet.ShouldProcess($TaskName, 'Delete scheduled task')) {
            Invoke-Schtasks @('/Delete', '/TN', $TaskName, '/F')
            Write-Output "uninstalled scheduled task $TaskName"
        }
    }
    'start' {
        if ($PSCmdlet.ShouldProcess($TaskName, 'Start scheduled task')) {
            Invoke-Schtasks @('/Run', '/TN', $TaskName)
        }
    }
    'stop' {
        if ($PSCmdlet.ShouldProcess($TaskName, 'Stop scheduled task')) {
            Invoke-Schtasks @('/End', '/TN', $TaskName)
        }
    }
    'status' {
        & schtasks.exe /Query /TN $TaskName /FO LIST /V
        exit $LASTEXITCODE
    }
}
