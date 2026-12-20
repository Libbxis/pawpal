# Removes Pawpal installed by install.ps1. Settings stay in %APPDATA%\Pawpal unless -Purge.
param([switch]$Purge)
$ErrorActionPreference = 'SilentlyContinue'

$dir = Join-Path $env:LOCALAPPDATA 'Programs\Pawpal'

Add-Type -Namespace Pawpal -Name W -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
'@
$h = [Pawpal.W]::FindWindowW('PawpalCat', $null)
if ($h -ne [IntPtr]::Zero) {
    [void][Pawpal.W]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) # WM_CLOSE
    Get-Process pawpal | Wait-Process -Timeout 5
}

Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' Pawpal
Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Pawpal.lnk')
Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Pawpal' -Recurse
Remove-Item $dir -Recurse -Force
if ($Purge) { Remove-Item (Join-Path $env:APPDATA 'Pawpal') -Recurse -Force }
Write-Host 'Pawpal removed.'
