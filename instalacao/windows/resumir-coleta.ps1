<#
Junta as coletas de todos os computadores (coleta\*.json, gravadas pelo coletar-dados.ps1) numa
planilha: coleta\resumo.csv, uma linha por computador, pronta para abrir no Excel ou no Calc.

    powershell -ExecutionPolicy Bypass -File .\resumir-coleta.ps1
#>
$pasta = Join-Path $PSScriptRoot "coleta"
$arquivos = Get-ChildItem $pasta -Filter *.json -ErrorAction SilentlyContinue
if (-not $arquivos) { throw "Nenhuma coleta em $pasta." }

$linhas = foreach ($a in $arquivos) {
    $c = Get-Content $a.FullName -Raw -Encoding UTF8 | ConvertFrom-Json
    $placa = $c.rede.placas | Where-Object { $_.gateway } | Select-Object -First 1
    if (-not $placa) { $placa = $c.rede.placas | Select-Object -First 1 }
    [pscustomobject]@{
        computador          = $c.sistema.computador
        coletado_em         = $c.coletado_em
        windows             = "$($c.sistema.windows) $($c.sistema.versao)"
        build               = $c.sistema.build
        idioma              = $c.sistema.idioma
        dominio             = $c.sistema.dominio
        processador         = $c.sistema.processador
        threads             = $c.sistema.threads
        memoria_gb          = $c.sistema.memoria_gb
        disco_livre_gb      = ($c.sistema.discos | ForEach-Object { $_.livre_gb }) -join " / "
        video               = ($c.sistema.video | ForEach-Object { $_.placa }) -join " / "
        telas               = $c.sistema.telas -join " / "
        ip                  = "$($placa.ipv4)/$($placa.prefixo)"
        gateway             = $placa.gateway
        dhcp                = $placa.dhcp
        perfil_rede         = $placa.perfil
        mac                 = $placa.mac
        proxy               = (@($c.rede.proxy_usuario, $c.rede.proxy_automatico) | Where-Object { $_ }) -join " "
        internet            = $c.rede.alcance.internet_https.alcancavel
        suap                = $c.rede.alcance.suap.alcancavel
        painel_8443         = $c.rede.alcance.painel.alcancavel
        usuario             = $c.contas.usuario_logado
        usuario_admin       = $c.contas.usuario_logado_e_admin
        usuario_e_matricula = $c.contas.usuario_parece_matricula
        login_automatico    = $c.contas.login_automatico
        antivirus           = $c.seguranca.antivirus -join " / "
        congelamento        = $c.seguranca.congelamento
        applocker           = $c.seguranca.applocker
        chrome              = $c.programas.navegadores.chrome
        edge                = $c.programas.navegadores.edge
        firefox             = $c.programas.navegadores.firefox
        desenvolvimento     = $c.programas.desenvolvimento -join " / "
        agente_instalado    = $c.atalaia.agente_instalado
    }
}
$saida = Join-Path $pasta "resumo.csv"
# Ponto e vírgula: o Excel em português abre direto nas colunas certas.
$linhas | Sort-Object computador | Export-Csv $saida -NoTypeInformation -Delimiter ";" -Encoding UTF8
Write-Host "$(@($linhas).Count) computadores em $saida"
