# Builds Girens for Windows as it is handed out: the release build of the
# core and the app, with .NET and the Windows App SDK in it, as a folder
# and as a zip of that folder in windows\dist, and as the package for the
# Microsoft Store in windows\dist\store.
#
#   powershell -ExecutionPolicy Bypass -File windows\package.ps1
#
# Needs what building needs: the .NET SDK, Rust for the MSVC target and
# the C++ build tools; see windows\README.md.
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$project = Join-Path $here 'Girens\Girens.csproj'
$dist = Join-Path $here 'dist'
$folder = Join-Path $dist 'Girens'

if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
dotnet publish $project -c Release -r win-x64 --self-contained -o $folder --nologo -v q
if ($LASTEXITCODE -ne 0) { throw "The build failed." }

# What only helps whoever debugs it stays behind.
Get-ChildItem $folder -Recurse -Include *.pdb | Remove-Item -Force

$version = (Select-String -Path (Join-Path $here '..\Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
$zip = Join-Path $dist "Girens-$version-windows-x64.zip"
Compress-Archive -Path $folder -DestinationPath $zip
Write-Output "Made $zip"

# And the package for the Microsoft Store, which a release hands in
# (ci/msstore.py). The core is the one that was just built.
$manifest = Join-Path $here 'Girens\Package.appxmanifest'
if (-not (Select-String -Path $manifest -Pattern "Version=`"$([regex]::Escape($version))\.0`"" -Quiet)) {
    throw "Package.appxmanifest does not say version $version.0."
}
dotnet build $project -c Release -r win-x64 --self-contained -p:Store=true -p:SkipCore=true --nologo -v q
if ($LASTEXITCODE -ne 0) { throw "The build of the package failed." }
$upload = Get-ChildItem (Join-Path $dist 'store') -Filter *.msixupload | Select-Object -First 1
if (-not $upload) { throw "The build left no package for the Store." }
Write-Output "Made $($upload.FullName)"
exit 0
