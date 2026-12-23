# Stage the PAT-only Qoder SDK Gateway runtime into Tauri bundle resources.
[CmdletBinding()]
param(
    [string]$SourceRoot = '',
    [string]$Archive = '',
    [string]$ArchiveSha256 = ''
)

$ErrorActionPreference = 'Stop'
$tauriRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\src-tauri'))
$zip = Join-Path $tauriRoot 'qoder-sidecar.zip'
if ($Archive) {
    if ($ArchiveSha256 -notmatch '^[a-fA-F0-9]{64}$' -or
        (Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash -ine $ArchiveSha256) {
        throw 'QODER_SIDECAR_ARCHIVE_HASH_MISMATCH'
    }
    Copy-Item -LiteralPath $Archive -Destination $zip -Force
} else {
if ([string]::IsNullOrWhiteSpace($SourceRoot)) {
    $SourceRoot = Join-Path (Split-Path -Parent $PSCommandPath) '..\..\..'
}
$SourceRoot = (Resolve-Path -LiteralPath $SourceRoot).Path
$source = [IO.Path]::GetFullPath($SourceRoot)
$dest = [IO.Path]::GetFullPath((Join-Path $tauriRoot 'qoder-sidecar'))
if (-not $dest.StartsWith($tauriRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'QODER_SIDECAR_STAGE_SCOPE_INVALID'
}
foreach ($required in @('scripts\start_qoder_sdk_gateway.ps1', 'runtime\dependency-upgrade-20261218', 'runtime\upstream\opencodex')) {
    if (-not (Test-Path -LiteralPath (Join-Path $source $required))) {
        throw ('QODER_SIDECAR_STAGE_SOURCE_MISSING: ' + $required)
    }
}
New-Item -ItemType Directory -Path $dest -Force | Out-Null
foreach ($name in @('scripts', 'runtime', 'config')) {
    $target = Join-Path $dest $name
    if (Test-Path -LiteralPath $target) { Remove-Item -LiteralPath $target -Recurse -Force }
}

function Copy-SidecarPath([string]$relative, [string]$targetRelative = $relative) {
    $from = Join-Path $source $relative
    if (-not (Test-Path -LiteralPath $from)) { throw ('QODER_SIDECAR_STAGE_SOURCE_MISSING: ' + $relative) }
    $to = Join-Path $dest $targetRelative
    New-Item -ItemType Directory -Path (Split-Path -Parent $to) -Force | Out-Null
    if ((Get-Item -LiteralPath $from).PSIsContainer) {
        & robocopy $from $to /E /MT:16 /NFL /NDL /NJH /NJS /NP /R:1 /W:1 | Out-Null
        if ($LASTEXITCODE -ge 8) { throw ('QODER_SIDECAR_STAGE_COPY_FAILED: ' + $relative) }
    } else {
        Copy-Item -LiteralPath $from -Destination $to -Force
    }
}

Write-Output 'Staging Qoder SDK Gateway scripts/config...'
Copy-SidecarPath 'scripts'
Copy-SidecarPath 'config'
Copy-SidecarPath 'runtime\node-tools\node_modules\node\bin\node.exe' 'runtime\node-tools\node_modules\node\bin\node.exe'
Copy-SidecarPath 'runtime\audit-tools\node_modules\bun\bin\bun.exe' 'runtime\audit-tools\node_modules\bun\bin\bun.exe'
$codebuddyPin = Get-Content -LiteralPath (Join-Path $source 'config\model-integration-codebuddy-sdk.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$codebuddyPathMatch = [regex]::Match($codebuddyPin.root, '^(runtime/[A-Za-z0-9._/-]+/codebuddy-sdk)/node_modules/@tencent-ai/agent-sdk$')
if (-not $codebuddyPathMatch.Success -or $codebuddyPin.root -match '(^|/)\.\.(/|$)') {
    throw 'CODEBUDDY_SDK_STAGE_PIN_INVALID'
}
$codebuddyInstall = $codebuddyPathMatch.Groups[1].Value
Copy-SidecarPath ($codebuddyInstall + '/node_modules')
Copy-SidecarPath $codebuddyPin.lock_file
foreach ($name in @('sdk-cn', 'sdk-global')) {
    Copy-SidecarPath ('runtime\dependency-upgrade-20261218\' + $name)
}
Copy-SidecarPath 'runtime\dependency-upgrade-20261218\worker-cn-120\unpacked' 'workers\cn\unpacked'
Copy-SidecarPath 'runtime\dependency-upgrade-20261218\worker-global-120\unpacked' 'workers\global\unpacked'
Copy-SidecarPath 'runtime\dependency-upgrade-20261124\regional-request'
foreach ($name in @('src', 'node_modules')) {
    Copy-SidecarPath ('runtime\upstream\opencodex\' + $name) ('runtime\upstream\opencodex\' + $name)
}
foreach ($name in @('package.json', 'bun.lock', 'LICENSE')) {
    Copy-SidecarPath ('runtime\upstream\opencodex\' + $name) ('runtime\upstream\opencodex\' + $name)
}

if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($dest, $zip, [System.IO.Compression.CompressionLevel]::Optimal, $false)
}
$escapedZip = [Security.SecurityElement]::Escape($zip)
$wxsTemplate = @'
<?xml version="1.0" encoding="UTF-8"?>
<Wix xmlns="http://schemas.microsoft.com/wix/2006/wi">
  <Fragment>
    <DirectoryRef Id="INSTALLDIR">
      <Component Id="QoderSidecarArchive" Guid="4F03E8A7-5B8B-4D68-9B0E-9A0FB9D7B7C1" Win64="yes">
        <File Id="QoderSidecarArchiveFile" Source="__SOURCE__" Name="qoder-sidecar.zip" KeyPath="no" />
        <RegistryValue Root="HKCU" Key="Software\ccswitch\CC Switch" Name="QoderSidecarArchive" Type="integer" Value="1" KeyPath="yes" />
        <RemoveFile Id="RemoveQoderSidecarArchive" Name="qoder-sidecar.zip" On="uninstall" />
      </Component>
    </DirectoryRef>
  </Fragment>
</Wix>
'@
$generatedWxs = Join-Path $tauriRoot 'wix\qoder-sidecar.generated.wxs'
[IO.File]::WriteAllText($generatedWxs, $wxsTemplate.Replace('__SOURCE__', $escapedZip), [Text.UTF8Encoding]::new($false))
Write-Output ('QODER_SIDECAR_STAGED archive=' + $zip)
& node (Join-Path $PSScriptRoot 'stage-distribution-licenses.mjs')
if ($LASTEXITCODE -ne 0) { throw 'DISTRIBUTION_LICENSE_STAGE_FAILED' }
