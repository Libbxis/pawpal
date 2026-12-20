# Pawpal per-user installer. No admin rights needed.
#   powershell -ExecutionPolicy Bypass -File install.ps1 [-Autostart]
# Installs to %LOCALAPPDATA%\Programs\Pawpal, adds a Start Menu shortcut and an entry in
# Settings > Apps (which runs uninstall.ps1). -Autostart also starts Pawpal with Windows.
param([switch]$Autostart)
$ErrorActionPreference = 'Stop'

$dir = Join-Path $env:LOCALAPPDATA 'Programs\Pawpal'
$exe = Join-Path $dir 'pawpal.exe'
$ico = Join-Path $dir 'pawpal.ico'

# close a running Pawpal politely so it saves its position and stats
Add-Type -Namespace Pawpal -Name W -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
'@
$h = [Pawpal.W]::FindWindowW('PawpalCat', $null)
if ($h -ne [IntPtr]::Zero) {
    [void][Pawpal.W]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) # WM_CLOSE
    Get-Process pawpal -ErrorAction SilentlyContinue | Wait-Process -Timeout 5 -ErrorAction SilentlyContinue
}

New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'pawpal.exe') $exe -Force
Copy-Item (Join-Path $PSScriptRoot 'uninstall.ps1') $dir -Force
Start-Process $exe -ArgumentList '--icon', "`"$ico`"" -Wait

$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Pawpal.lnk'
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
$s.TargetPath = $exe
$s.WorkingDirectory = $dir
$s.IconLocation = $ico
$s.Description = 'Desktop pet that types along with you'
$s.Save()

$k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Pawpal'
New-Item $k -Force | Out-Null
$props = @{
    DisplayName     = 'Pawpal'
    DisplayVersion  = '0.2.0'
    Publisher       = 'Pawpal'
    DisplayIcon     = $ico
    InstallLocation = $dir
    UninstallString = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$dir\uninstall.ps1`""
}
foreach ($p in $props.GetEnumerator()) { Set-ItemProperty $k $p.Key $p.Value }
Set-ItemProperty $k NoModify 1 -Type DWord
Set-ItemProperty $k NoRepair 1 -Type DWord

if ($Autostart) {
    Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' Pawpal "`"$exe`""
}

Start-Process $exe
Write-Host "Pawpal installed to $dir"
