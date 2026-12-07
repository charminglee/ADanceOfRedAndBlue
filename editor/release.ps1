#Requires -Version 7.0

$ErrorActionPreference = 'Stop'
$buildDirectory = Join-Path $PSScriptRoot 'build'
$releaseDirectory = Join-Path $PSScriptRoot 'release'

Push-Location -LiteralPath $PSScriptRoot
try {
    $executable = cargo build --release --locked --bin adrb-chart-studio --target-dir $buildDirectory --message-format=json-render-diagnostics |
        ForEach-Object {
            $message = ConvertFrom-Json -InputObject $_
            if ($message.reason -eq 'compiler-artifact' -and $message.target.name -eq 'adrb-chart-studio' -and $message.executable) {
                $message.executable
            }
        } | Select-Object -Last 1
    if ($LASTEXITCODE -ne 0 -or !$executable) {
        throw '编辑器构建失败，未生成发布包。'
    }

    $destination = Join-Path $releaseDirectory (Split-Path -Path $executable -Leaf)
    $stagingDirectory = Join-Path (Split-Path -Path $PSScriptRoot -Parent) '.tmp'
    $stagedFile = Join-Path $stagingDirectory "$([guid]::NewGuid().ToString('N')).release-tmp"
    [IO.Directory]::CreateDirectory($releaseDirectory) | Out-Null
    [IO.Directory]::CreateDirectory($stagingDirectory) | Out-Null
    try {
        [IO.File]::Copy($executable, $stagedFile)
        [IO.File]::Move($stagedFile, $destination, $true)
    } finally {
        [IO.File]::Delete($stagedFile)
    }
    $registration = Start-Process -FilePath $destination -ArgumentList '--register-adofai' -WindowStyle Hidden -Wait -PassThru
    if ($registration.ExitCode -ne 0) {
        throw '注册 .adofai 文件关联失败。'
    }
    Get-Item -LiteralPath $destination
} finally {
    Pop-Location
}
