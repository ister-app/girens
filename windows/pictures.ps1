# Takes the pictures the page in the Microsoft Store shows: a debug build
# walks through a few pages in each language and writes its window to
# windows\store\<language>\NN-<name>.png, which the release sends along
# (ci/msstore.py).
#
#   powershell -ExecutionPolicy Bypass -File windows\pictures.ps1
#
# It shows what the server has that Girens is signed in to on this computer,
# so sign in first (a debug build, or the app itself) to a server whose
# covers may be shown: the one of ci/ister-stack has media that were made
# for it. -DataDir names another folder than %LOCALAPPDATA%\Girens to read
# the accounts from. Close Girens before starting this.
#
# -Pages is what to show, as `name: steps` apart by `|`, the steps as in
# GIRENS_DEBUG_DO without their seconds (see Girens\Debugging.cs) and apart
# by `,`. What is here by default fits the libraries of ci/ister-stack:
# shows, films, music and books.
#
# -Size is what the window shows, which may be more than the screen has: the
# Store wants 1366 by 768 or larger.
param(
    [string]$Size = '1600x900',
    [string[]]$Languages = @('en', 'nl'),
    [string]$DataDir = '',
    [string]$Pages = 'home: go home | show: open-newest 1 1 | album: open-newest 3 1 | player: play-newest 3 1, player | books: player close, stop, go library 4 | film: open-newest 2 1',
    # Seconds a page gets to fetch what it shows before its picture is taken.
    [int]$Wait = 8
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$project = Join-Path $here 'Girens\Girens.csproj'
# What the Store calls the languages.
$folders = @{ en = 'en-us'; nl = 'nl-nl' }

dotnet build $project -c Debug --nologo -v q
if ($LASTEXITCODE -ne 0) { throw "The build failed." }
$program = Get-ChildItem (Join-Path $here 'Girens\bin\Debug') -Recurse -Filter Girens.exe | Select-Object -First 1
if (-not $program) { throw "The build left no Girens.exe." }

foreach ($language in $Languages) {
    if (-not $folders.ContainsKey($language)) { throw "The Store has no folder here for the language $language." }
    $folder = Join-Path $here "store\$($folders[$language])"
    New-Item -ItemType Directory -Force $folder | Out-Null
    Remove-Item (Join-Path $folder '*.png') -Force -ErrorAction SilentlyContinue

    # The size first, then each page with its picture, and then it closes.
    $at = 4
    $steps = @("inside $Size@2")
    $number = 0
    foreach ($page in $Pages.Split('|')) {
        $name, $does = $page.Split(':', 2).Trim()
        $number++
        # A step gets as long as a page before the next one.
        foreach ($step in $does.Split(',').Trim()) {
            $steps += "$step@$at"
            $at += $Wait
        }
        $steps += "shot $(Join-Path $folder ('{0:d2}-{1}.png' -f $number, $name))@$at"
        $at += 1
    }
    $steps += "quit@$at"

    $env:GIRENS_DEBUG_DO = $steps -join ';'
    $env:GIRENS_LANGUAGE = $language
    if ($DataDir) { $env:GIRENS_DATA_DIR = $DataDir }
    Write-Output "Taking the pictures in $language ($at seconds)"
    $run = Start-Process $program.FullName -PassThru
    if (-not $run.WaitForExit(($at + 60) * 1000)) {
        $run.Kill()
        throw "Girens did not close by itself; see girens.log in its data folder."
    }
    $taken = @(Get-ChildItem $folder -Filter *.png)
    if ($taken.Count -ne $number) { throw "$($taken.Count) of the $number pictures were taken; see girens.log in the data folder." }
    Write-Output "Made $($taken.Count) pictures in $folder"
}
Remove-Item Env:GIRENS_DEBUG_DO, Env:GIRENS_LANGUAGE -ErrorAction SilentlyContinue
exit 0
