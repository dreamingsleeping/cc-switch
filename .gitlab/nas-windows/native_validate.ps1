param([string]$Msi,[string]$RawExe,[string]$ExpectedSdk,[string]$Output)
$ErrorActionPreference='Stop'
Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1') -Force
$source=$env:CI_PROJECT_DIR
$version=(Get-Content (Join-Path $source 'package.json') -Encoding UTF8 -Raw | ConvertFrom-Json).version
$smoke=Join-Path $env:LOCALAPPDATA 'tauri/WixTools314/smoke.exe'
& $smoke -nologo $Msi *> (Join-Path $Output 'native-ice.log')
if($LASTEXITCODE -ne 0){throw 'Native MSI ICE failed'}
$installer=New-Object -ComObject WindowsInstaller.Installer
$db=$installer.OpenDatabase($Msi,0)
$view=$db.OpenView('SELECT `Value` FROM `Property` WHERE `Property` = ''UpgradeCode''')
$view.Execute();$row=$view.Fetch()
if($row.StringData(1) -ne '{55F90CA4-617A-5350-A7CF-F6F24252866B}'){throw 'Upgrade identity changed'}
$view.Close()
foreach($obj in @($row,$view,$db,$installer)){$null=[Runtime.InteropServices.Marshal]::ReleaseComObject($obj)}
$extract=Join-Path $Output ('extract-'+[Guid]::NewGuid().ToString('N').Substring(0,8))
New-Item -ItemType Directory -Path $extract | Out-Null
$p=Start-Process msiexec.exe -ArgumentList @('/a',('"'+$Msi+'"'),'/qn','/norestart',('TARGETDIR="'+$extract+'"'),'/l*v',('"'+(Join-Path $Output 'admin-extract.log')+'"')) -WindowStyle Hidden -Wait -PassThru
if($p.ExitCode -ne 0){throw ('Administrative extraction failed: '+$p.ExitCode)}
$exe=@(Get-ChildItem -LiteralPath $extract -Recurse -Filter cc-switch.exe)
$sdk=@(Get-ChildItem -LiteralPath $extract -Recurse -Filter qoder-sidecar.zip)
if($exe.Count -ne 1 -or $sdk.Count -ne 1 -or $exe[0].VersionInfo.ProductVersion -ne $version){throw 'Payload version/count mismatch'}
if((Get-FileHash -LiteralPath $sdk[0].FullName).Hash -ine $ExpectedSdk){throw 'Embedded SDK differs from fixed input'}
$packedHash=& $env:NAS_NATIVE_PYTHON (Join-Path $source '.gitlab/nas-windows/verify_executable_payload.py') $RawExe $exe[0].FullName
if($LASTEXITCODE -ne 0){throw 'Executable input verification failed'}
$licenses=& $env:NAS_NATIVE_PYTHON (Join-Path $source '.gitlab/nas-windows/verify_installer_licenses.py') $source $exe[0].DirectoryName
if($LASTEXITCODE -ne 0){throw 'License/NOTICE verification failed'}
[ordered]@{source_sha=$env:CI_COMMIT_SHA;pipeline_id=$env:CI_PIPELINE_ID;version=$version;msi_sha256=(Get-FileHash -LiteralPath $Msi).Hash.ToLowerInvariant();embedded_exe_sha256=$packedHash;sidecar_sha256=$ExpectedSdk;native_ice_passed=$true;upgrade_code='{55F90CA4-617A-5350-A7CF-F6F24252866B}';licenses=($licenses|ConvertFrom-Json);installed=$false} | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $source 'nas-native-validation.json') -Encoding UTF8
Write-Output 'Native MSI, original executable, SDK and installed license contents verified'
