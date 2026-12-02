# Removes what the test build of the desktop app ("VibeDeck Dev", identifier com.vibedeck.desktop.dev) keeps:
# its data, the sign-in and the WebView2 folder. The installed app (com.vibedeck.desktop) is never touched.
# Uso: .\scripts\dev-clean.ps1           lista o que seria removido (nada é apagado)
#      .\scripts\dev-clean.ps1 -Apply    remove, com o app de teste fechado
param([switch]$Apply)

$identifier = 'com.vibedeck.desktop.dev'
$folders = @($env:LOCALAPPDATA, $env:APPDATA) | Where-Object { $_ } | ForEach-Object { Join-Path $_ $identifier }

# The folder names are built here and nowhere else; anything that does not end like this is not removed.
foreach ($folder in $folders) {
  if ((Split-Path $folder -Leaf) -ne $identifier) { throw "Pasta inesperada: $folder" }
}

$running = Get-Process vibedeck -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -like '*\target\debug\vibedeck.exe' }
if ($Apply -and $running) {
  Write-Host 'O app de teste está aberto. Feche-o e rode de novo.'
  exit 1
}

$found = $false
foreach ($folder in $folders) {
  if (-not (Test-Path -LiteralPath $folder)) { Write-Host "Não existe: $folder"; continue }
  $found = $true
  $size = (Get-ChildItem -LiteralPath $folder -Recurse -File -Force -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
  Write-Host ("{0}  ({1:N1} MB)" -f $folder, ($size / 1MB))
  if ($Apply) { Remove-Item -LiteralPath $folder -Recurse -Force; Write-Host '  removida' }
}
if ($found -and -not $Apply) { Write-Host 'Nada foi apagado. Para remover: .\scripts\dev-clean.ps1 -Apply' }
