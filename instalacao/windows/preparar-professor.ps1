<#
Prepara o computador do professor (Windows 10/11). Rode num PowerShell de administrador, na pasta
do pacote:

    powershell -ExecutionPolicy Bypass -File .\preparar-professor.ps1

Copia o painel para C:\Program Files\Atalaia\atalaia.exe, cria o atalho na área de trabalho
pública e libera no firewall o que o painel escuta: 8443/TCP (agentes) e 48555/UDP (descoberta),
em todos os perfis de rede. Apaga as regras de bloqueio que o Windows cria quando alguém clica em
"Cancelar" no aviso do firewall, que valeriam mais que a liberação.

Depois, NA CONTA DO PROFESSOR (não na do administrador), gere o arquivo de pareamento:

    "C:\Program Files\Atalaia\atalaia.exe" --pareamento "%USERPROFILE%\Desktop\atalaia-pareamento.txt" --laboratorio LAB03

O código fica na pasta da conta que abre o painel (%LOCALAPPDATA%\Atalaia\painel). Gerado em
outra conta, os agentes não reconhecem o painel.
#>
$ErrorActionPreference = "Stop"
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
         ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw "Abra o PowerShell como administrador." }

$origem  = Join-Path $PSScriptRoot "atalaia.exe"
$destino = Join-Path $env:ProgramFiles "Atalaia"
$exe     = Join-Path $destino "atalaia.exe"
if (-not (Test-Path $origem)) { throw "atalaia.exe não está nesta pasta." }

# Painel aberto (reinstalação): fecha e espera sair, senão o arquivo continua em uso.
Get-Process atalaia -ErrorAction SilentlyContinue | Stop-Process -Force -PassThru |
    Wait-Process -Timeout 15 -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $destino | Out-Null
# O Windows ainda segura o arquivo por alguns segundos depois que o processo sai.
for ($tentativa = 1; ; $tentativa++) {
    try { Copy-Item $origem $exe -Force -ErrorAction Stop; break }
    catch {
        if ($tentativa -ge 10) { throw "Não foi possível substituir $exe (o painel ainda está aberto?): $_" }
        Start-Sleep -Seconds 1
    }
}
Unblock-File $exe -ErrorAction SilentlyContinue

# Regras antigas e bloqueios criados pelo aviso do firewall para qualquer cópia do painel.
Remove-NetFirewallRule -Group "Atalaia" -ErrorAction SilentlyContinue
Get-NetFirewallApplicationFilter -ErrorAction SilentlyContinue |
    Where-Object { $_.Program -match '\\atalaia(-painel)?\.exe$' } |
    Get-NetFirewallRule -ErrorAction SilentlyContinue |
    Where-Object { $_.Action -eq "Block" } |
    Remove-NetFirewallRule -ErrorAction SilentlyContinue

New-NetFirewallRule -DisplayName "Atalaia painel (agentes)" -Group "Atalaia" -Direction Inbound `
    -Protocol TCP -LocalPort 8443 -Action Allow -Profile Any | Out-Null
New-NetFirewallRule -DisplayName "Atalaia painel (descoberta)" -Group "Atalaia" -Direction Inbound `
    -Protocol UDP -LocalPort 48555 -Action Allow -Profile Any | Out-Null

$atalho = (New-Object -ComObject WScript.Shell).CreateShortcut(
    (Join-Path ([Environment]::GetFolderPath("CommonDesktopDirectory")) "Atalaia - Painel do Professor.lnk"))
$atalho.TargetPath = $exe
$atalho.WorkingDirectory = $destino
$atalho.Save()

$ips = Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
    Where-Object { $_.IPAddress -notmatch '^(127\.|169\.254\.)' } | ForEach-Object { $_.IPAddress }
Write-Host ""
Write-Host "Painel instalado em $exe"
Write-Host "Firewall liberado: 8443/TCP e 48555/UDP (todos os perfis)."
Write-Host "IP deste computador: $($ips -join ', ')"
Write-Host ""
Write-Host "Agora, na conta do professor, gere o arquivo de pareamento:"
Write-Host "  `"$exe`" --pareamento `"%USERPROFILE%\Desktop\atalaia-pareamento.txt`" --laboratorio LAB03"
Write-Host "(troque LAB03 pelo laboratório onde será a avaliação)"
