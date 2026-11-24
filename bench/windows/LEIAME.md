# Kit de medição no Windows

O laboratório é Windows, então os números que valem são os do Windows. Este kit compara o mesmo
detector em **Go** e em **Python + psutil**, de dois jeitos:

- psutil **atual**: lê os detalhes de todos os processos a cada ronda;
- psutil **otimizado**: abre só os processos novos.

Use um notebook **pessoal** com Windows 10 ou 11. O item 11.2 do edital proíbe testar em
laboratório sem autorização.

## Como rodar

1. Instale o Python 3.11 ou mais novo (python.org) e marque "Add to PATH".
2. Abra o PowerShell **nesta pasta** e rode:

   ```powershell
   py -m pip install psutil
   py rodar_windows.py
   ```

   A rodada completa leva uns 10 minutos (`--rapido`: uns 3). Feche programas pesados antes.
   O antivírus pode perguntar sobre o `dorme.exe`: é um programa que só espera 30 segundos.
   O teste copia ele com o nome `ollama.exe` para simular programa proibido.
3. No fim aparece uma tabela. Mande a tabela e o arquivo `resultados-windows.json` no grupo.

## O que tem aqui

| Arquivo | O que é |
|---|---|
| `detector-go.exe` | detector em Go para Windows (código em `go/`) |
| `detector_psutil.py` | detector em Python + psutil (`--modo atual` ou `--modo otimizado`) |
| `dorme.exe` | programa que só espera (código em `dorme/`) |
| `rodar_windows.py` | roda tudo e mede |

Se alguém compilar um `detector-rust.exe` e colocar nesta pasta, ele entra na comparação sozinho.

Para recompilar os executáveis de qualquer sistema: `sh compilar.sh` (precisa de Go).
