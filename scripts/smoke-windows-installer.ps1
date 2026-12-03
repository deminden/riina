[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][string]$Inventory,
    [Parameter(Mandatory)][string]$Fixture,
    [Parameter(Mandatory)][string]$ReportPath,
    [switch]$HostedGraphics,
    [switch]$PrivateDesktop
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if (Get-Process -Name riina -ErrorAction SilentlyContinue) { throw 'Close Riina before installer verification to keep profile preservation checks isolated' }
$Installer = (Resolve-Path -LiteralPath $Installer).Path
$Inventory = (Resolve-Path -LiteralPath $Inventory).Path
$Fixture = (Resolve-Path -LiteralPath $Fixture).Path
$ReportPath = [IO.Path]::GetFullPath($ReportPath)
$record = Get-Content -LiteralPath $Inventory -Raw | ConvertFrom-Json
if ((Get-FileHash -LiteralPath $Installer).Hash.ToLower() -ne $record.installer_sha256) { throw 'Installer checksum differs' }
if (Test-Path -LiteralPath $ReportPath) { throw 'Refusing a stale installer report' }
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{575C5AEC-C763-49F6-BF2A-0D34BB908A94}_is1'
$installedApp = Join-Path $env:LOCALAPPDATA 'Programs\Riina\riina.exe'
if ((Test-Path -LiteralPath $uninstallKey) -or (Test-Path -LiteralPath $installedApp)) {
    throw 'An installed Riina already exists. Installer verification requires a separate Windows profile.'
}
$root = Join-Path ([IO.Path]::GetTempPath()) ('riina-installer-' + [guid]::NewGuid())
$destination = Join-Path $root 'Unicode test é\Riina player'
$group = 'Riina'
$shortcutFolder = Join-Path ([Environment]::GetFolderPath('Programs')) $group
$desktopShortcut = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Riina.lnk'
$jumpListIdentity = 'org.riina.player'
if ((Test-Path -LiteralPath $shortcutFolder) -or (Test-Path -LiteralPath $desktopShortcut)) {
    throw 'Existing Riina shortcuts must not be replaced during an installer smoke test'
}
$profile = Join-Path $env:LOCALAPPDATA 'riina'
function Profile-Hashes {
    $hashes = @{}
    if (Test-Path -LiteralPath $profile) {
        Get-ChildItem -LiteralPath $profile -Recurse -File | ForEach-Object {
            $hashes[$_.FullName] = (Get-FileHash -LiteralPath $_.FullName).Hash
        }
    }
    return $hashes
}
$profileBefore = Profile-Hashes
function Assert-ProfileUnchanged($Expected) {
    $actual = Profile-Hashes
    if ($Expected.Count -ne $actual.Count) { throw 'User profile file count changed during installation or uninstall' }
    foreach ($name in $Expected.Keys) {
        if ($Expected[$name] -ne $actual[$name]) { throw 'User preferences/history changed during installation or uninstall' }
    }
}
$script:uninstallStarted = $false
New-Item -ItemType Directory -Path $root -Force | Out-Null
function Run-Setup([string]$Stage, [string]$Tasks = '') {
    $process = Start-Process -FilePath $Installer -WindowStyle Hidden -PassThru -ArgumentList @(
        '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-',
        ('/DIR="' + $destination + '"'),
        ('/TASKS="' + $Tasks + '"'),('/LOG="' + (Join-Path $root ($Stage + '.log')) + '"'))
    $setupHandle = $process.Handle
    if (!$process.WaitForExit(90000)) { Stop-Process -Id $process.Id; throw 'Installer timed out' }
    $process.Refresh()
    if ($null -eq $process.ExitCode -or $process.ExitCode -ne 0) { throw "Installer $Stage failed: exit=$($process.ExitCode), handle=$setupHandle. Logs: $root" }
}
function Verify-Payload {
    foreach ($entry in $record.payload_files.psobject.Properties) {
        $file = Join-Path $destination $entry.Name
        if (!(Test-Path -LiteralPath $file -PathType Leaf) -or
            (Get-FileHash -LiteralPath $file).Hash.ToLower() -ne $entry.Value) {
            throw "Installed payload differs: $($entry.Name)"
        }
    }
    $expected = @($record.payload_files.psobject.Properties.Name)
    foreach ($file in Get-ChildItem -LiteralPath $destination -Recurse -File) {
        $relative = [IO.Path]::GetRelativePath($destination, $file.FullName).Replace('\','/')
        if ($relative -notin $expected -and $relative -notmatch '^unins[0-9]+\.(exe|dat|msg)$') {
            throw "Unexpected installed payload: $relative"
        }
    }
    $registration = Get-ItemProperty -LiteralPath $uninstallKey
    if ($registration.DisplayVersion -ne $record.version -or $registration.InstallLocation.TrimEnd('\') -ne $destination) {
        throw 'Windows uninstall registration differs'
    }
    Verify-Shortcut (Join-Path $shortcutFolder 'Riina.lnk')
}
function Verify-Shortcut([string]$Path) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Shortcut is missing: $Path" }
    $shell = New-Object -ComObject Shell.Application
    $folder = $shell.NameSpace((Split-Path -LiteralPath $Path))
    if ($null -eq $folder) { throw "Shell could not open the shortcut folder: $Path" }
    $item = $folder.ParseName([IO.Path]::GetFileName($Path))
    if ($null -eq $item -or $item.GetLink.Path -ne (Join-Path $destination 'riina.exe')) {
        throw "Shortcut target differs: $Path"
    }
    if ($item.ExtendedProperty('System.AppUserModel.ID') -cne $jumpListIdentity) {
        throw "Shortcut Jump List identity differs: $Path"
    }
}
function Run-Uninstall {
    if ($script:uninstallStarted) { return }
    $uninstaller = Join-Path $destination 'unins000.exe'
    if (Test-Path -LiteralPath $uninstaller) {
        $script:uninstallStarted = $true
        $process = Start-Process -FilePath $uninstaller -WindowStyle Hidden -PassThru -ArgumentList @(
            '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/LOG="' + (Join-Path $root 'uninstall.log') + '"'))
        # Retain the native handle while the short-lived uninstall launcher runs.
        $uninstallHandle = $process.Handle
        if (!$process.WaitForExit(90000)) { Stop-Process -Id $process.Id; throw 'Uninstall timed out' }
        $process.Refresh()
        if ($null -eq $process.ExitCode -or $process.ExitCode -ne 0) {
            throw "Uninstall failed: exit=$($process.ExitCode), handle=$uninstallHandle. Logs: $root"
        }
        # Inno's temporary clone finishes self-deletion after the original EXE
        # exits. Wait for that bounded cleanup, never launch another uninstaller.
        $cleanup = [Diagnostics.Stopwatch]::StartNew()
        while (Test-Path -LiteralPath $uninstaller) {
            if ($cleanup.Elapsed.TotalSeconds -gt 10) { throw 'Uninstaller self-cleanup did not finish' }
            Start-Sleep -Milliseconds 100
        }
    }
}
try {
    Run-Setup 'install'
    Verify-Payload
    if (Test-Path -LiteralPath $desktopShortcut) { throw 'Desktop shortcut must be opt-in' }
    # Reinstall exercises stable identity and same-version replacement, before the
    # test-only hosted graphics files are added to the installed directory.
    Run-Setup 'upgrade' 'desktopicon'
    Verify-Payload
    Verify-Shortcut $desktopShortcut
    Assert-ProfileUnchanged $profileBefore
    if ($HostedGraphics) {
        python (Join-Path $PSScriptRoot 'prepare-windows-ci-graphics.py') --application $destination --archive (Join-Path $root 'mesa.7z')
    }
    & (Join-Path $PSScriptRoot 'smoke-windows-package.ps1') -Executable (Join-Path $destination 'riina.exe') -Fixture $Fixture -ReportPath ($ReportPath + '.playback.json') -PrivateDesktop:$PrivateDesktop
    # Remove only the two files staged by the hosted check. They are not installer
    # payload, so the uninstaller must never be responsible for deleting them.
    if ($HostedGraphics) {
        foreach ($name in @('opengl32.dll','libgallium_wgl.dll')) {
            Remove-Item -LiteralPath (Join-Path $destination $name)
        }
    }
    # Playback can create disposable thumbnail caches through the Windows known
    # folder API, independently of the test preference path. Compare uninstall
    # against the post-playback state; install/reinstall were compared above.
    $profileBeforeUninstall = Profile-Hashes
    Run-Uninstall
    if ((Test-Path -LiteralPath (Join-Path $destination 'riina.exe')) -or
        (Test-Path -LiteralPath $uninstallKey) -or (Test-Path -LiteralPath $shortcutFolder) -or
        (Test-Path -LiteralPath $desktopShortcut)) {
        throw 'Uninstall left application files, registration or shortcuts'
    }
    foreach ($name in $record.payload_files.psobject.Properties.Name) {
        if (Test-Path -LiteralPath (Join-Path $destination $name)) { throw "Uninstall left payload file: $name" }
    }
    Assert-ProfileUnchanged $profileBeforeUninstall
    @{
        version = $record.version; source_commit = $record.source_commit
        installer_sha256 = $record.installer_sha256
        installed_payload_matches_portable = $true; same_version_reinstall = $true
        start_menu_shortcut = $true; uninstall_registration = $true
        shortcut_app_user_model_id = $jumpListIdentity
        desktop_shortcut_opt_in = $true
        installed_application_smoke = $true; uninstall = $true; profile_preserved = $true
        hosted_software_graphics = [bool]$HostedGraphics
    } | ConvertTo-Json | Set-Content -LiteralPath $ReportPath -Encoding utf8NoBOM
    Write-Output "Installer install/reinstall/playback/uninstall passed: $ReportPath"
} catch {
    $_ | Out-String | Set-Content -LiteralPath ($ReportPath + '.failure.log') -Encoding utf8NoBOM
    throw
} finally {
    try {
        Run-Uninstall
    } finally {
        # .NET's per-user temp directory can differ from runner.temp. Keep the
        # exact install/uninstall logs beside the report on every exit path.
        foreach ($name in @('install','upgrade','uninstall')) {
            $log = Join-Path $root ($name + '.log')
            if (Test-Path -LiteralPath $log) {
                Copy-Item -LiteralPath $log -Destination ($ReportPath + '.' + $name + '.log') -Force
            }
        }
    }
}
