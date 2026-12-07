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

function Copy-DirectoryTree {
    param(
        [Parameter(Mandatory)]
        [string]$Source,
        [Parameter(Mandatory)]
        [string]$Destination,
        [string[]]$ExcludeDirs = @()
    )
    [IO.Directory]::CreateDirectory($Destination) | Out-Null
    $args = @($Source, $Destination, '/E', '/NFL', '/NDL', '/NJH', '/NJS', '/NC', '/NS', '/NP', '/MT')
    if ($ExcludeDirs.Count -gt 0) {
        $args += '/XD'
        $args += $ExcludeDirs
    }
    & robocopy @args | Out-Null
    if ($LASTEXITCODE -ge 8) {
        throw "复制目录失败：$Source -> $Destination（robocopy 退出码 $LASTEXITCODE）"
    }
}

function Add-VirtualEnv($repository, $destination) {
    $venvRoot = Join-Path $repository '.venv'
    $venvPython = Join-Path $venvRoot 'Scripts\python.exe'
    $venvSitePackages = Join-Path $venvRoot 'Lib\site-packages'
    if (!(Test-Path -LiteralPath $venvPython -PathType Leaf)) {
        throw "未找到项目虚拟环境：$venvPython"
    }
    if (!(Test-Path -LiteralPath $venvSitePackages -PathType Container)) {
        throw "未找到项目虚拟环境依赖目录：$venvSitePackages"
    }

    $basePrefix = (& $venvPython -c 'import sys; print(sys.base_prefix)').Trim()
    if ($LASTEXITCODE -ne 0 -or !$basePrefix -or !(Test-Path -LiteralPath $basePrefix -PathType Container)) {
        throw '无法从项目虚拟环境解析基础 Python 路径。'
    }

    $dllsDir = Join-Path $destination 'DLLs'
    $libDir = Join-Path $destination 'Lib'
    $sitePackagesDir = Join-Path $libDir 'site-packages'
    [IO.Directory]::CreateDirectory($destination) | Out-Null

    foreach ($pattern in @('python.exe', 'pythonw.exe', 'python*.dll', 'vcruntime140*.dll')) {
        Get-ChildItem -LiteralPath $basePrefix -File -Filter $pattern | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $destination $_.Name)
        }
    }
    if (!(Test-Path -LiteralPath (Join-Path $destination 'python.exe') -PathType Leaf)) {
        throw "基础 Python 目录缺少 python.exe：$basePrefix"
    }

    $baseDlls = Join-Path $basePrefix 'DLLs'
    if (Test-Path -LiteralPath $baseDlls -PathType Container) {
        Copy-DirectoryTree -Source $baseDlls -Destination $dllsDir -ExcludeDirs @('__pycache__')
    }
    Copy-DirectoryTree -Source (Join-Path $basePrefix 'Lib') -Destination $libDir -ExcludeDirs @(
        'site-packages', 'test', 'tests', 'idlelib', 'tkinter', 'turtledemo', 'ensurepip', '__pycache__'
    )
    Copy-DirectoryTree -Source $venvSitePackages -Destination $sitePackagesDir -ExcludeDirs @('__pycache__')
}

function Compile-PythonTree($pythonExe, [string[]]$targets) {
    $existing = @($targets | Where-Object { Test-Path -LiteralPath $_ })
    if ($existing.Count -eq 0) {
        return
    }
    & $pythonExe -m compileall -q -j 0 -f @existing
    if ($LASTEXITCODE -ne 0) {
        throw '编译打包后的虚拟环境字节码失败。'
    }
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
    $stagedPython = Join-Path $stagedResources 'python'
    Add-VirtualEnv $repository $stagedPython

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
    $stemScript = Join-Path $repository '.agents/skills/adrb-chart-design/scripts/extract_stem_waveforms.py'
    if (Test-Path -LiteralPath $stemScript -PathType Leaf) {
        $stemTarget = Join-Path $stagedResources 'scripts/extract_stem_waveforms.py'
        [IO.Directory]::CreateDirectory((Split-Path -Path $stemTarget -Parent)) | Out-Null
        Copy-Item -LiteralPath $stemScript -Destination $stemTarget
    }

    Compile-PythonTree (Join-Path $stagedPython 'python.exe') @(
        (Join-Path $stagedPython 'Lib')
        (Join-Path $stagedResources 'editor')
        (Join-Path $stagedResources 'tools')
        (Join-Path $stagedResources 'src\bp')
        (Join-Path $stagedResources 'scripts')
    )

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
