@echo off
setlocal
chcp 65001 >nul
set "ADRB_RELEASE_SCRIPT=%~f0"
where pwsh >nul 2>nul
if errorlevel 1 (
    echo 未找到 PowerShell 7 ^(pwsh^)，请先安装 PowerShell 7。
    pause
    exit /b 1
)
pwsh -NoProfile -ExecutionPolicy Bypass -Command "$code = (Get-Content -LiteralPath $env:ADRB_RELEASE_SCRIPT -Raw).Split('#' + '---PS---', 2)[1]; & ([ScriptBlock]::Create($code)) (Split-Path -Path $env:ADRB_RELEASE_SCRIPT -Parent)"
exit /b %ERRORLEVEL%
#---PS---
param(
    [Parameter(Mandatory)]
    [string]$ScriptRoot
)

$ErrorActionPreference = 'Stop'

function Test-StandaloneConsole {
    if ([Console]::IsInputRedirected -or $env:CMDCMDLINE -notmatch '(?i)(^|\s)/c(\s|$)') {
        return $false
    }
    Add-Type -Namespace AdrbRelease -Name Console -MemberDefinition '
        [DllImport("kernel32.dll")]
        public static extern uint GetConsoleProcessList(uint[] list, uint count);
    ' -ErrorAction SilentlyContinue
    $processes = New-Object uint[] 4
    return ([AdrbRelease.Console]::GetConsoleProcessList($processes, $processes.Length) -le 2)
}

$repository = Split-Path -Path $ScriptRoot -Parent
$buildDirectory = Join-Path $ScriptRoot 'build'
$releaseDirectory = Join-Path $ScriptRoot 'release'
$stagingRoot = Join-Path $repository '.tmp/editor-release'
$stage = Join-Path $stagingRoot ([guid]::NewGuid().ToString('N'))

function Add-PythonRuntime($destination) {
    $version = '3.13.14'
    $architecture, $sha256 = switch ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture) {
        'X64' { 'amd64', '90b4e5b9898b72d744650524bff92377c367f44bd5fbd09e3148656c080ad907' }
        'Arm64' { 'arm64', '8b5bfc935a24b55c17410aa0b21016ebeee225c96addf008d1d3cd83ff52eb43' }
        'X86' { 'win32', 'dfa69c8fe09c10a725a8f7311d5ce2bb24cddfabcae660cca9d70539ff0b3dab' }
        default { throw '此 Windows 架构没有可用的 Python 嵌入包。' }
    }
    $filename = "python-$version-embed-$architecture.zip"
    $archive = Join-Path $stagingRoot $filename
    if (!(Test-Path -LiteralPath $archive -PathType Leaf) -or (Get-FileHash -LiteralPath $archive).Hash -ne $sha256) {
        $download = Join-Path $stage $filename
        Invoke-WebRequest -Uri "https://www.python.org/ftp/python/$version/$filename" -OutFile $download -MaximumRetryCount 2
        if ((Get-FileHash -LiteralPath $download).Hash -ne $sha256) {
            throw 'Python 嵌入包的 SHA-256 校验失败。'
        }
        [IO.File]::Move($download, $archive, $true)
    }
    Expand-Archive -LiteralPath $archive -DestinationPath $destination
}

$exitCode = 0
Push-Location -LiteralPath $ScriptRoot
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
    $stagedFile = Join-Path $stage 'adrb-chart-studio.exe'
    $stagedResources = Join-Path $stage 'resources'
    $installedResources = Join-Path $releaseDirectory 'resources'
    $previousResources = Join-Path $stage 'previous-resources'
    [IO.Directory]::CreateDirectory($releaseDirectory) | Out-Null
    [IO.Directory]::CreateDirectory($stagedResources) | Out-Null
    [IO.File]::Copy($executable, $stagedFile)
    Add-PythonRuntime (Join-Path $stagedResources 'python')

    $modSources = @(
        'src/bp/adrb_scripts/common'
        'src/bp/adrb_scripts/lib'
        'src/bp/adrb_scripts/modules/arcade'
        'src/bp/adrb_scripts/modules/renderer'
    ) | ForEach-Object { Get-ChildItem -LiteralPath (Join-Path $repository $_) -Recurse -File -Filter '*.py' }
    $resourcePaths = @(
        'editor/preview.py'
        'editor/preview_atlas.py'
        'editor/preview_runtime.py'
        'tools/convert_chart.py'
        'tools/build_tracks.py'
        'src/rp/shaders/glsl'
        'src/rp/textures/entity/adrb/font_atlas.png'
        'src/rp/textures/entity/adrb/graphics_atlas.png'
    ) + @($modSources | ForEach-Object { [IO.Path]::GetRelativePath($repository, $_.FullName) })
    foreach ($relative in $resourcePaths) {
        $target = Join-Path $stagedResources $relative
        [IO.Directory]::CreateDirectory((Split-Path -Path $target -Parent)) | Out-Null
        Copy-Item -LiteralPath (Join-Path $repository $relative) -Destination $target -Recurse
    }

    if (Test-Path -LiteralPath $installedResources) {
        [IO.Directory]::Move($installedResources, $previousResources)
    }
    try {
        [IO.Directory]::Move($stagedResources, $installedResources)
        [IO.File]::Move($stagedFile, $destination, $true)
    } catch {
        if (Test-Path -LiteralPath $installedResources) {
            [IO.Directory]::Move($installedResources, $stagedResources)
        }
        if (Test-Path -LiteralPath $previousResources) {
            [IO.Directory]::Move($previousResources, $installedResources)
        }
        throw
    }
    $registration = Start-Process -FilePath $destination -ArgumentList '--register-adofai' -WindowStyle Hidden -Wait -PassThru
    if ($registration.ExitCode -ne 0) {
        throw '注册 .adofai 文件关联失败。'
    }
    Get-Item -LiteralPath $destination
} catch {
    $exitCode = 1
    Write-Host $_.Exception.Message -ForegroundColor Red
} finally {
    Pop-Location
    if (Test-Path -LiteralPath $stage) {
        $resolvedStage = (Resolve-Path -LiteralPath $stage).ProviderPath
        $resolvedRoot = (Resolve-Path -LiteralPath $stagingRoot).ProviderPath + [IO.Path]::DirectorySeparatorChar
        if ($resolvedStage.StartsWith($resolvedRoot, [StringComparison]::OrdinalIgnoreCase)) {
            Remove-Item -LiteralPath $resolvedStage -Recurse -Force
        }
    }
    if ($exitCode -ne 0 -and (Test-StandaloneConsole)) {
        Write-Host ''
        Write-Host '发布失败，按任意键关闭...' -ForegroundColor Red
        [Console]::ReadKey($true) | Out-Null
    }
}

exit $exitCode
