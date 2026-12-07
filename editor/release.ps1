#Requires -Version 7.0

$ErrorActionPreference = 'Stop'
$repository = Split-Path -Path $PSScriptRoot -Parent
$buildDirectory = Join-Path $PSScriptRoot 'build'
$releaseDirectory = Join-Path $PSScriptRoot 'release'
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
    $stemScriptSource = Join-Path $repository '.agents/skills/adrb-chart-design/scripts/extract_stem_waveforms.py'
    $stemScriptTarget = Join-Path $stagedResources 'scripts/extract_stem_waveforms.py'
    [IO.Directory]::CreateDirectory((Split-Path -Path $stemScriptTarget -Parent)) | Out-Null
    Copy-Item -LiteralPath $stemScriptSource -Destination $stemScriptTarget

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
} finally {
    Pop-Location
    if (Test-Path -LiteralPath $stage) {
        $resolvedStage = (Resolve-Path -LiteralPath $stage).ProviderPath
        $resolvedRoot = (Resolve-Path -LiteralPath $stagingRoot).ProviderPath + [IO.Path]::DirectorySeparatorChar
        if ($resolvedStage.StartsWith($resolvedRoot, [StringComparison]::OrdinalIgnoreCase)) {
            Remove-Item -LiteralPath $resolvedStage -Recurse -Force
        }
    }
}
