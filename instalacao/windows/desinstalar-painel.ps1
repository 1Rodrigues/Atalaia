<#
Remove o painel do professor. Rode num PowerShell de administrador:

    .\desinstalar-painel.ps1 [-ApagarDados]

Sem -ApagarDados, os registros das avaliações (%LOCALAPPDATA%\Atalaia\painel) são mantidos.
#>
param([switch]$ApagarDados)
$ErrorActionPreference = "Continue"
$destino = Join-Path $env:ProgramFiles "Atalaia"
Get-Process atalaia-painel -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-NetFirewallRule -Group "Atalaia" -ErrorAction SilentlyContinue
Remove-Item (Join-Path $destino "atalaia-painel.exe") -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path ([Environment]::GetFolderPath("CommonDesktopDirectory")) "Atalaia - Painel do Professor.lnk") -ErrorAction SilentlyContinue
if ((Test-Path $destino) -and -not (Get-ChildItem $destino -Force)) { Remove-Item $destino -Force }
if ($ApagarDados) {
    Remove-Item (Join-Path $env:LOCALAPPDATA "Atalaia\painel") -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Registros das avaliações apagados."
}
Write-Host "Painel removido."
