# PowerShell 7. Run after building the compact Windows x64 binary.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Notes,
    [string]$SigningKey = "$HOME\.tauri\dockforge.key",
    [string]$SevenZip = "$env:ProgramFiles\7-Zip\7z.exe"
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$config = Get-Content -Raw -LiteralPath "$root\src-tauri\tauri.conf.json" | ConvertFrom-Json
$version = $config.version
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$root\target" }
$exe = Get-Item -LiteralPath "$target\compact\dockforge-app.exe"
if ($version -notmatch '^\d+\.\d+\.\d+$' -or $exe.VersionInfo.ProductVersion -ne $version) {
    throw "Version mismatch between tauri.conf.json and the Windows binary ($($exe.VersionInfo.ProductVersion))"
}
if ((Get-Content -LiteralPath "$SigningKey.pub" -Raw).Trim() -cne $config.plugins.updater.pubkey) {
    throw 'Signing public key does not match the updater public key'
}
$out = "$root\target\distribution\$version"
$name = "DockForge-v$version-windows-x64.zip"
$zip = Join-Path $out $name
$null = New-Item -ItemType Directory -Path "$out\DockForge" -Force
if (Test-Path -LiteralPath $zip) { throw "Package already exists: $zip" }
Copy-Item -LiteralPath $exe.FullName -Destination "$out\DockForge\DockForge.exe"
$readme = [IO.File]::ReadAllText("$root\docs\windows.txt").Replace('{version}', $version)
[IO.File]::WriteAllText("$out\DockForge\使用说明.txt", $readme, [Text.Encoding]::UTF8)

Push-Location -LiteralPath $out
try {
    & $SevenZip a -tzip -mm=Deflate -mx=9 -mfb=258 -mpass=15 -mcu=on -mtc=off -mmt=2 -bso0 -bsp0 -bse2 -spf2 $zip 'DockForge\DockForge.exe' 'DockForge\使用说明.txt'
    if ($LASTEXITCODE) { throw 'Failed to create archive' }
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        $entries = $archive.Entries.FullName
        if ($entries.Count -ne 2 -or $entries -cnotcontains 'DockForge/DockForge.exe' -or $entries -cnotcontains 'DockForge/使用说明.txt') {
            throw 'Unexpected archive contents'
        }
        foreach ($entry in $archive.Entries) {
            $stream = $entry.Open()
            try {
                if ((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash -LiteralPath $entry.FullName).Hash) {
                    throw "Archive checksum mismatch for $($entry.FullName)"
                }
            } finally { $stream.Dispose() }
        }
    } finally { $archive.Dispose() }
} finally { Pop-Location }

& pnpm --dir "$root\frontend" exec tauri signer sign -f $SigningKey --app-version $version $zip | Out-Null
if ($LASTEXITCODE) { throw 'Unable to sign updater package' }
$platform = @{
    url = "https://github.com/1969585050/dockforge/releases/download/v$version/$name"
    signature = (Get-Content -LiteralPath "$zip.sig" -Raw).Trim()
}
$manifest = [ordered]@{
    version = $version
    notes = $Notes
    pub_date = [DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = @{ 'windows-x86_64' = $platform }
}
[IO.File]::WriteAllText("$out\latest.json", ($manifest | ConvertTo-Json -Depth 4))
$checksums = foreach ($file in @($zip, "$zip.sig", "$out\latest.json")) {
    (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant() + '  ' + (Split-Path -Leaf $file)
}
[IO.File]::WriteAllLines("$out\SHA256SUMS.txt", [string[]]$checksums)
$env:DOCKFORGE_TEST_RELEASE = $out
try {
    # Keep test binaries separate from the small distribution build.
    & cargo test --locked --manifest-path "$root\Cargo.toml" --target-dir "$root\target" -p dockforge-app --lib verify_release_and_reject_modified_package -- --ignored
    if ($LASTEXITCODE) { throw 'Updater signature or package verification failed' }
} finally { Remove-Item Env:DOCKFORGE_TEST_RELEASE }
Write-Output "Verified $zip"
