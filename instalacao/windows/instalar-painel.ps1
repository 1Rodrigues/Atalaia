<#
Instala o painel do professor (Windows 10/11). Rode num PowerShell de administrador:

    .\instalar-painel.ps1

Cria: C:\Program Files\Atalaia\atalaia-painel.exe, um atalho na área de trabalho pública e
duas regras de entrada no firewall (8443/TCP para os agentes, 48555/UDP para a descoberta).
Os registros das avaliações ficam em %LOCALAPPDATA%\Atalaia\painel do usuário que abrir o painel.
#>
$ErrorActionPreference = "Stop"
$origem  = Join-Path $PSScriptRoot "atalaia-painel.exe"
$destino = Join-Path $env:ProgramFiles "Atalaia"
$exe     = Join-Path $destino "atalaia-painel.exe"
if (-not (Test-Path $origem)) { throw "atalaia-painel.exe não está nesta pasta." }

New-Item -ItemType Directory -Force -Path $destino | Out-Null
Copy-Item $origem $exe -Force

Remove-NetFirewallRule -Group "Atalaia" -ErrorAction SilentlyContinue
New-NetFirewallRule -DisplayName "Atalaia painel (agentes)" -Group "Atalaia" -Direction Inbound `
    -Protocol TCP -LocalPort 8443 -Program $exe -Action Allow -Profile Any | Out-Null
New-NetFirewallRule -DisplayName "Atalaia painel (descoberta)" -Group "Atalaia" -Direction Inbound `
    -Protocol UDP -LocalPort 48555 -Program $exe -Action Allow -Profile Any | Out-Null

$atalho = (New-Object -ComObject WScript.Shell).CreateShortcut(
    (Join-Path ([Environment]::GetFolderPath("CommonDesktopDirectory")) "Atalaia - Painel do Professor.lnk"))
$atalho.TargetPath = $exe
$atalho.WorkingDirectory = $destino
$atalho.Save()
Write-Host "Painel instalado. Abra 'Atalaia - Painel do Professor' na área de trabalho."
