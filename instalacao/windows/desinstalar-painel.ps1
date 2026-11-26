<#
Remove o painel do professor. Rode num PowerShell de administrador:

    powershell -ExecutionPolicy Bypass -File .\desinstalar-painel.ps1

Os registros das avaliações (%LOCALAPPDATA%\Atalaia\painel de cada conta) são mantidos: apague
essa pasta à mão para descartar também o pareamento e os registros.
#>
$ErrorActionPreference = "Continue"
$destino = Join-Path $env:ProgramFiles "Atalaia"
Get-Process atalaia -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-NetFirewallRule -Group "Atalaia" -ErrorAction SilentlyContinue
Remove-Item (Join-Path $destino "atalaia.exe") -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path ([Environment]::GetFolderPath("CommonDesktopDirectory")) "Atalaia - Painel do Professor.lnk") -ErrorAction SilentlyContinue
if ((Test-Path $destino) -and -not (Get-ChildItem $destino -Force)) { Remove-Item $destino -Force }
Write-Host "Painel removido. Os registros das avaliações continuam em %LOCALAPPDATA%\Atalaia\painel."
