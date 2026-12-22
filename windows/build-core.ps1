# Builds what the Windows app has in common with the other interfaces of
# Girens: girens-bridge as a DLL, and the C# file to call it with. The
# project of the app runs this before it builds.
#
#     windows\build-core.ps1 [-Debug]
#
# It needs cargo with the MSVC toolchain and the C++ build tools of Visual
# Studio. libmpv and FFmpeg come ready-made from
# https://github.com/shinchiro/mpv-winbuild-cmake.
param([switch]$Debug)

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$profile = if ($Debug) { 'debug' } else { 'release' }
$target = 'x86_64-pc-windows-msvc'
# The libmpv the app is built with.
$mpv = 'mpv-dev-x86_64-20261210-git-afd386480c'
$mpvRelease = '20261210'
# The generator of the C# file: the version that goes with the `uniffi` in
# `crates/girens-bridge/Cargo.toml`.
$bindgen = 'v0.12.1+v0.32.2'

function Invoke-Checked {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed ($LASTEXITCODE)" }
}

$work = Join-Path $PWD 'windows\.core'
$mpvDir = Join-Path $work $mpv
if (-not (Test-Path (Join-Path $mpvDir 'mpv.lib'))) {
    if (Test-Path $mpvDir) { Remove-Item -Recurse $mpvDir }
    New-Item -ItemType Directory -Force $mpvDir | Out-Null
    $archive = Join-Path $work "$mpv.7z"
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest -UseBasicParsing -OutFile $archive `
        "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/$mpvRelease/$mpv.7z"
    # The tar of Windows reads 7z.
    Invoke-Checked tar @('-xf', $archive, '-C', $mpvDir)
    Remove-Item $archive
    # The archive has the library to link with in the form MinGW wants; the
    # linker of Visual Studio gets its own from the list of what the DLL
    # has.
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $tools = & $vswhere -latest -products * -find 'VC\Tools\MSVC\**\bin\Hostx64\x64\lib.exe' |
        Select-Object -Last 1 | Split-Path
    if (-not $tools) { throw 'The C++ build tools of Visual Studio were not found' }
    $names = & "$tools\dumpbin.exe" /nologo /exports "$mpvDir\libmpv-2.dll" |
        ForEach-Object { if ($_ -match '^\s+\d+\s+[0-9A-F]+\s+[0-9A-F]{8}\s+(mpv_\w+)') { $Matches[1] } }
    if (-not $names) { throw 'libmpv-2.dll does not tell what it has' }
    Set-Content -Encoding ascii "$mpvDir\mpv.def" (@('EXPORTS') + $names)
    Invoke-Checked "$tools\lib.exe" @('/nologo', "/def:$mpvDir\mpv.def", '/name:libmpv-2.dll', '/machine:x64', "/out:$mpvDir\mpv.lib")
}

$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = "-L $mpvDir"
$build = @('build', '-p', 'girens-bridge', '--target', $target)
if (-not $Debug) { $build += '--release' }
Invoke-Checked cargo $build

$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
$library = Join-Path $targetDir "$target\$profile\girens_bridge.dll"
$native = 'windows\Girens\native'
New-Item -ItemType Directory -Force $native | Out-Null
Copy-Item $library $native
Copy-Item (Join-Path $mpvDir 'libmpv-2.dll') $native

$generator = Join-Path $work "bindgen-$bindgen\bin\uniffi-bindgen-cs.exe"
if (-not (Test-Path $generator)) {
    Invoke-Checked cargo @('install', 'uniffi-bindgen-cs', '--locked',
        '--git', 'https://github.com/NordSecurity/uniffi-bindgen-cs', '--tag', $bindgen,
        '--root', (Join-Path $work "bindgen-$bindgen"))
}
Invoke-Checked $generator @('--library', '--no-format', $library, '--config', 'crates\girens-bridge\uniffi.toml',
    '--out-dir', 'windows\Girens\Generated')
# Two names of the bridge mean something else in C# where the generator
# writes them. `Stream` (a sound or subtitle track) hides the streams its
# own helpers read through, and inside the events of the player `Skippable`
# is the event itself, not the kind of part it carries.
$bindings = Join-Path $PWD 'windows\Girens\Generated\girens_bridge.cs'
$text = [IO.File]::ReadAllText($bindings)
$text = [regex]::Replace($text, '(?<![\w.])Stream (?=stream\b|InnerStream\b)', 'System.IO.Stream ')
$text = [regex]::Replace($text, '(public record Skippable \(\s+)Skippable\? ', '$1global::Girens.Core.Skippable? ')
[IO.File]::WriteAllText($bindings, $text)
Write-Host "The core for Windows is built ($profile)"
exit 0
