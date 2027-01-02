# Builds what "I have no server" at sign-in starts, and what helps a cluster
# transcode: the Ister server, with the PostgreSQL and the FFmpeg it runs
# as programs, in windows\Girens\native\ister-server. The project of the
# app runs this before a release build, and copies that folder next to the
# program (crates\girens-core\src\local_server.rs looks for it there).
#
#     windows\build-server.ps1
#
# Which server, PostgreSQL and FFmpeg is in ci\pins.env. It needs cargo with
# the MSVC toolchain and git. FFmpeg is built from source with MinGW, by
# build-aux\ffmpeg-server.sh in the MINGW64 shell of MSYS2 (C:\msys64, or
# where MSYS2_ROOT says); without MSYS2, put an ffmpeg.exe and ffprobe.exe
# built elsewhere (the same script cross-compiles them on Linux) in
# windows\.core\ffmpeg-server.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$target = 'x86_64-pc-windows-msvc'
$work = Join-Path $PWD 'windows\.core'
$out = Join-Path $PWD 'windows\Girens\native\ister-server'

function Invoke-Checked {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed ($LASTEXITCODE)" }
}

$pins = @{}
foreach ($line in Get-Content 'ci\pins.env') {
    if ($line -match '^([A-Za-z0-9_]+)=(.*)$') { $pins[$Matches[1]] = $Matches[2] }
}
$serverRef = $pins['SERVER_REF']
$postgresVersion = $pins['POSTGRES_VERSION']
$postgresChecksum = $pins['POSTGRES_SHA256_x86_64_pc_windows_msvc']
$wanted = "$serverRef $postgresVersion $($pins['FFMPEG_TAG']) $($pins['FFMPEG_REF']) $($pins['X264_REF'])"
$stamp = Join-Path $out '.built'
if ((Test-Path $stamp) -and ((Get-Content $stamp -Raw).Trim() -eq $wanted)) {
    Write-Host 'The server for Windows is already built'
    exit 0
}
New-Item -ItemType Directory -Force $work | Out-Null

# The server, from the commit that is pinned.
$source = Join-Path $work 'server'
$have = if (Test-Path (Join-Path $source '.git')) { (& git -C $source rev-parse HEAD) } else { '' }
if ($have -ne $serverRef) {
    if (Test-Path $source) { Remove-Item -Recurse -Force $source }
    Invoke-Checked git @('init', '-q', $source)
    Invoke-Checked git @('-C', $source, 'fetch', '-q', '--depth', '1', 'https://github.com/ister-app/server', $serverRef)
    Invoke-Checked git @('-C', $source, 'checkout', '-q', 'FETCH_HEAD')
}
# The assembly of the TLS library, ready-made: no NASM is needed then.
$env:AWS_LC_SYS_PREBUILT_NASM = '1'
# Its own directory for what is built, outside the checkout, so that a new
# commit does not start from nothing.
$serverTarget = Join-Path $work 'server-target'
$flags = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $null
Invoke-Checked cargo @('build', '--release', '--locked', '-p', 'ister-server', '--target', $target,
    '--manifest-path', (Join-Path $source 'rust\Cargo.toml'), '--target-dir', $serverTarget)
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $flags

# PostgreSQL, ready-made, checked against the checksum that is pinned.
$postgres = "postgresql-$postgresVersion-$target"
$postgresDir = Join-Path $work $postgres
if (-not (Test-Path (Join-Path $postgresDir 'bin\postgres.exe'))) {
    if (Test-Path $postgresDir) { Remove-Item -Recurse -Force $postgresDir }
    $archive = Join-Path $work "$postgres.tar.gz"
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest -UseBasicParsing -OutFile $archive `
        "https://github.com/theseus-rs/postgresql-binaries/releases/download/$postgresVersion/$postgres.tar.gz"
    $found = (Get-FileHash -Algorithm SHA256 $archive).Hash.ToLowerInvariant()
    if ($found -ne $postgresChecksum) { throw "$postgres.tar.gz has checksum $found, not $postgresChecksum" }
    Invoke-Checked tar @('-xf', $archive, '-C', $work)
    Remove-Item $archive
}

# FFmpeg, from source.
$ffmpegDir = Join-Path $work 'ffmpeg-server'
$msys = if ($env:MSYS2_ROOT) { $env:MSYS2_ROOT } else { 'C:\msys64' }
$bash = Join-Path $msys 'usr\bin\bash.exe'
if (Test-Path $bash) {
    $env:MSYSTEM = 'MINGW64'
    $env:CHERE_INVOKING = '1'
    Invoke-Checked $bash @('-lc', 'pacman -S --needed --noconfirm make git nasm mingw-w64-x86_64-gcc mingw-w64-x86_64-pkgconf')
    Invoke-Checked $bash @('-lc', 'build-aux/ffmpeg-server.sh windows/.core/ffmpeg-build windows/.core/ffmpeg-server')
} elseif (-not (Test-Path (Join-Path $ffmpegDir 'ffprobe.exe'))) {
    throw "There is no MSYS2 in $msys to build FFmpeg with, and no ffmpeg.exe and ffprobe.exe in $ffmpegDir."
}

if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force (Join-Path $out 'postgres') | Out-Null
Copy-Item (Join-Path $serverTarget "$target\release\ister-server.exe") $out
Copy-Item (Join-Path $ffmpegDir 'ffmpeg.exe'), (Join-Path $ffmpegDir 'ffprobe.exe') $out
# Of PostgreSQL what runs it, and the licences of what it is made of; not
# what is there to build other programs against it.
foreach ($part in 'bin', 'lib', 'share') {
    Copy-Item -Recurse (Join-Path $postgresDir $part) (Join-Path $out 'postgres')
}
foreach ($part in 'COPYRIGHT', 'LICENSE', 'dependency-notices') {
    $from = Join-Path $postgresDir $part
    if (Test-Path $from) { Copy-Item -Recurse $from (Join-Path $out 'postgres') }
}
Set-Content -Encoding ascii $stamp $wanted
Write-Host "The server for Windows is in $out"
exit 0
