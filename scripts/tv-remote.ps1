# Sends remote-control keys to an Android TV over ADB, to test the TV layout on the real device.
# Usage: .\scripts\tv-remote.ps1 up|down|left|right|ok|hold|back|menu|play|next|prev|ff|rew [-Device <ip:port>]
# The device can also come from $env:VIBEDECK_TV. "hold" is a long press of OK (opens the context menu of the
# focused item).
param(
  [Parameter(Mandatory = $true)][string]$Key,
  [string]$Device = $env:VIBEDECK_TV
)

if (-not $Device) { throw 'Informe a TV: -Device <ip:porta> ou defina $env:VIBEDECK_TV.' }

$adb = if ($env:ANDROID_HOME) { Join-Path $env:ANDROID_HOME 'platform-tools\adb.exe' } else { 'adb' }
if (-not (Test-Path $adb)) { $adb = 'adb' }

# Android key codes for the remote's buttons.
$codes = @{
  up = 19; down = 20; left = 21; right = 22
  ok = 23; hold = 23; back = 4; menu = 82
  play = 85; prev = 88; next = 87; ff = 90; rew = 89
}
if (-not $codes.ContainsKey($Key)) { throw "Unknown key '$Key'. Use: $($codes.Keys -join ', ')" }

if ($Key -eq 'hold') {
  & $adb -s $Device shell input keyevent --longpress $codes[$Key]
} else {
  & $adb -s $Device shell input keyevent $codes[$Key]
}
