[CmdletBinding()]
param(
    [ValidateSet('Release')]
    [string]$Configuration = 'Release',
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
$appRoot = Split-Path -Parent $PSScriptRoot
$staging = $null
$repositoryRoot = Split-Path -Parent $appRoot
Push-Location $appRoot
try {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'Install Rust with rustup, then reopen Developer PowerShell for Visual Studio.'
    }
    if (-not (Get-Command cl.exe -ErrorAction SilentlyContinue)) {
        throw 'Run this script in Developer PowerShell for Visual Studio 2022 with Desktop development with C++ installed.'
    }
    if (-not $SkipTests) {
        & cargo test --locked -p mixdio-core --target x86_64-pc-windows-msvc
        if ($LASTEXITCODE -ne 0) { throw 'Core tests failed; no package was created.' }
    }
    $buildArguments = @('build', '--locked', '-p', 'mixdio', '--target', 'x86_64-pc-windows-msvc')
    if ($Configuration -eq 'Release') { $buildArguments += '--release' }
    # Leave the folders of this machine, and with them the name of its user, out of the program.
    # These flags take the place of those in .cargo/config.toml, so they repeat them.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $flags = @(
        '-C', 'target-feature=+crt-static',
        "--remap-path-prefix=$repositoryRoot=mixdio",
        "--remap-path-prefix=$cargoHome=cargo"
    )
    if ($env:CARGO_TARGET_DIR) {
        $flags += "--remap-path-prefix=$([System.IO.Path]::GetFullPath([System.IO.Path]::Combine($appRoot, $env:CARGO_TARGET_DIR)))=target"
    }
    $previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    & cargo @buildArguments
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    if ($LASTEXITCODE -ne 0) { throw 'Windows build failed; no package was created.' }

    $metadataJson = & cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Could not read the application version.' }
    $metadata = $metadataJson | ConvertFrom-Json
    $appVersion = ($metadata.packages | Where-Object { $_.name -eq 'mixdio' }).version
    $profileName = $Configuration.ToLowerInvariant()
    $packageName = "Mixdio-$appVersion-windows-x64-portable"
    $distRoot = Join-Path $appRoot 'dist'
    $staging = Join-Path $distRoot (".windows-package-" + [guid]::NewGuid().ToString('N'))
    $destination = Join-Path $staging $packageName
    New-Item -ItemType Directory -Path $destination -Force | Out-Null
    $executable = Join-Path $metadata.target_directory "x86_64-pc-windows-msvc\$profileName\mixdio.exe"
    Copy-Item -LiteralPath $executable -Destination $destination
    foreach ($document in @('LICENSE.md', 'README.md', 'RELEASES.md', 'CHANGELOG.md', 'PRIVACY.md')) {
        Copy-Item -LiteralPath (Join-Path $repositoryRoot $document) -Destination $destination
    }
    & cargo run --quiet --locked -p mixdio-core --example notices -- x86_64-pc-windows-msvc (Join-Path $destination 'THIRD-PARTY.txt')
    if ($LASTEXITCODE -ne 0) { throw 'Could not collect the licenses of included work.' }
    @"
Mixdio $appVersion

Run mixdio.exe, and add the folder with your music. Nothing needs to be installed.

Your library and preferences are kept in your Windows profile, under
%LOCALAPPDATA%\Tremors\Mixdio. Set MIXDIO_DATA_DIR to keep them somewhere else.
Your music files only change when you save edits to them.

Windows may warn that it does not know this app, because it is not signed.
Compare its checksum with the one on the release page, then choose
"More info" and "Run anyway".

Licensed under GNU GPL v3; see LICENSE.md. THIRD-PARTY.txt has the licenses of
included work. The source code of this version is at
https://github.com/qtremors/mixdio/tree/v$appVersion
"@ | Set-Content -LiteralPath (Join-Path $destination 'README.txt') -Encoding UTF8
    # NSIS-LICENSES.txt belongs to the installer, not the portable ZIP.
    $nsisLicenses = Join-Path $destination 'NSIS-LICENSES.txt'
    Copy-Item -LiteralPath (Join-Path $appRoot 'installer/licenses/NSIS.txt') -Destination $nsisLicenses
    $installer = Join-Path $distRoot "Mixdio-$appVersion-windows-x64-setup.exe"
    & (Join-Path $PSScriptRoot 'build-installer.ps1') -PayloadDirectory $destination `
        -Version $appVersion -OutputPath $installer
    Remove-Item -LiteralPath $nsisLicenses -Force
    $archive = Join-Path $distRoot "$packageName.zip"
    $payloadFiles = Get-ChildItem -LiteralPath $destination -File | Where-Object { $_.Name -ne 'NSIS-LICENSES.txt' }
    Compress-Archive -LiteralPath $payloadFiles.FullName -DestinationPath $archive -Force
    $hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $packageName.zip" | Set-Content -LiteralPath "$archive.sha256" -Encoding ASCII
    Write-Host "Created $archive"
}
finally {
    Pop-Location
    if ($staging -and (Test-Path -LiteralPath $staging)) {
        $resolvedStaging = (Resolve-Path -LiteralPath $staging).Path
        $expectedDist = [System.IO.Path]::GetFullPath((Join-Path $appRoot 'dist'))
        if (-not $resolvedStaging.StartsWith($expectedDist + [System.IO.Path]::DirectorySeparatorChar, [System.StringComparison]::OrdinalIgnoreCase)) {
            throw 'Refusing to remove staging outside the distribution directory.'
        }
        Remove-Item -LiteralPath $resolvedStaging -Recurse -Force
    }
}
