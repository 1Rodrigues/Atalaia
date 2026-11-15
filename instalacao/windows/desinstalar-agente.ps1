<#
Remove o agente do Atalaia por completo, sem deixar resíduos. Rode num PowerShell de administrador:

    .\desinstalar-agente.ps1
#>
$ErrorActionPreference = "Continue"
$destino = Join-Path $env:ProgramFiles "Atalaia"
$dados   = Join-Path $env:ProgramData "Atalaia"

# 1) Avisa o agente que é manutenção: assim ele sai sem tentar se reerguer.
$pastaAgente = Join-Path $dados "agente"
if (Test-Path $pastaAgente) {
    New-Item -ItemType File -Force -Path (Join-Path $pastaAgente "manutencao") | Out-Null
    Start-Sleep -Seconds 3
}
# 2) Para e remove as tarefas agendadas.
foreach ($nome in "Atalaia Vigia", "Atalaia Nucleo", "Atalaia Auxiliar") {
    Stop-ScheduledTask -TaskName $nome -ErrorAction SilentlyContinue
    Unregister-ScheduledTask -TaskName $nome -Confirm:$false -ErrorAction SilentlyContinue
}
Get-Process atalaia-agente -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 1
# 3) Apaga programa e dados do agente (o painel, se estiver neste computador, fica).
Remove-Item (Join-Path $destino "atalaia-agente.exe") -Force -ErrorAction SilentlyContinue
Remove-Item $pastaAgente -Recurse -Force -ErrorAction SilentlyContinue
foreach ($pasta in $destino, $dados) {
    if ((Test-Path $pasta) -and -not (Get-ChildItem $pasta -Force)) { Remove-Item $pasta -Force }
}
Write-Host "Agente removido. Nenhuma configuração do sistema foi alterada."
