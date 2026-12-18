# Adds a "Lookout Studio" shortcut to the Start menu (search "Lookout", or right-click it there
# and choose "Pin to taskbar"), with the orb icon, listening to what the PC plays. Then, if Lookout
# has run before, tells Windows to keep its tray icon visible instead of hiding it under the ^.
# Run it again after moving the folder. Nothing else is changed.
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\release\lookout-studio.exe'
if (-not (Test-Path $exe)) { Write-Host "Build it first: cargo build --release"; exit 1 }
$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Lookout Studio.lnk'
$sh = New-Object -ComObject WScript.Shell
$s = $sh.CreateShortcut($lnk)
$s.TargetPath = $exe
$s.Arguments = '--input loopback:default'
$s.WorkingDirectory = $root
$s.IconLocation = (Join-Path $root 'assets\lookout.ico') + ',0'
$s.Description = "Lookout Studio: an artist's companion for Ableton Live"
$s.Save()
Write-Host "Start menu shortcut: $lnk"
$promoted = 0
Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue | ForEach-Object {
    $p = Get-ItemProperty $_.PSPath
    if ($p.ExecutablePath -like '*lookout-studio.exe') {
        Set-ItemProperty $_.PSPath -Name IsPromoted -Value 1 -Type DWord
        $promoted++
    }
}
if ($promoted) { Write-Host "Tray icon set to always show ($promoted entry)." }
else { Write-Host "Tray: start Lookout once, then run this again to keep its icon visible." }
