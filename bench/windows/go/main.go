//go:build windows

// Detector de referência para Windows (Go, só biblioteca padrão + chamadas ao sistema).
// Mesma ideia das versões de Linux (../../linguagens/python/detector.py), com as APIs do Windows:
//   - processos: CreateToolhelp32Snapshot (nome + PID de todos, numa chamada só);
//     só PID novo é examinado (no Windows todo programa novo ganha PID novo);
//   - caminho do executável: QueryFullProcessImageNameW;
//   - linha de comando: NtQueryInformationProcess(ProcessCommandLineInformation);
//   - portas em escuta: GetExtendedTcpTable (IPv4 e IPv6).
//
// Compilar (de qualquer sistema): GOOS=windows GOARCH=amd64 go build -o detector-go.exe .
package main

import (
	"bufio"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"syscall"
	"time"
	"unsafe"
)

var (
	kernel32                   = syscall.NewLazyDLL("kernel32.dll")
	iphlpapi                   = syscall.NewLazyDLL("iphlpapi.dll")
	ntdll                      = syscall.NewLazyDLL("ntdll.dll")
	shell32                    = syscall.NewLazyDLL("shell32.dll")
	procQueryFullProcessImage  = kernel32.NewProc("QueryFullProcessImageNameW")
	procGetExtendedTcpTable    = iphlpapi.NewProc("GetExtendedTcpTable")
	procNtQueryInformationProc = ntdll.NewProc("NtQueryInformationProcess")
	procCommandLineToArgvW     = shell32.NewProc("CommandLineToArgvW")
	procLocalFree              = kernel32.NewProc("LocalFree")
)

const (
	processQueryLimitedInformation = 0x1000
	processCommandLineInformation  = 60
	tcpTableOwnerPidListener       = 3
	afInet                         = 2
	afInet6                        = 23
)

var interpretadores = map[string]bool{"python": true, "python3": true, "pythonw": true, "node": true,
	"java": true, "javaw": true, "cmd": true, "powershell": true, "pwsh": true, "wscript": true, "cscript": true}

type chaveHash struct {
	caminho string
	size    int64
	mtime   int64
}

type achado struct {
	tipo, valor string
	pid         int
}

type detector struct {
	nomes, hashes map[string]bool
	portas        map[int]bool
	vistos        map[uint32]string
	cache         map[chaveHash]string
	abertas       map[int]bool
}

func base(s string) string {
	b := strings.ToLower(filepath.Base(strings.ReplaceAll(s, "/", `\`)))
	if i := strings.LastIndexByte(b, '\\'); i >= 0 {
		b = b[i+1:]
	}
	return strings.TrimSuffix(b, ".exe")
}

func carregarLista(caminho string) *detector {
	d := &detector{nomes: map[string]bool{}, hashes: map[string]bool{}, portas: map[int]bool{},
		vistos: map[uint32]string{}, cache: map[chaveHash]string{}, abertas: map[int]bool{}}
	f, err := os.Open(caminho)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(2)
	}
	defer f.Close()
	s := bufio.NewScanner(f)
	for s.Scan() {
		linha := strings.TrimSpace(s.Text())
		if linha == "" || strings.HasPrefix(linha, "#") {
			continue
		}
		tipo, valor, _ := strings.Cut(linha, ":")
		switch tipo {
		case "nome":
			d.nomes[strings.ToLower(valor)] = true
		case "hash":
			d.hashes[strings.ToLower(valor)] = true
		case "porta":
			if p, err := strconv.Atoi(valor); err == nil {
				d.portas[p] = true
			}
		}
	}
	return d
}

func caminhoExe(h syscall.Handle) string {
	buf := make([]uint16, 1024)
	n := uint32(len(buf))
	r, _, _ := procQueryFullProcessImage.Call(uintptr(h), 0, uintptr(unsafe.Pointer(&buf[0])), uintptr(unsafe.Pointer(&n)))
	if r == 0 {
		return ""
	}
	return syscall.UTF16ToString(buf[:n])
}

func linhaDeComando(h syscall.Handle) []string {
	buf := make([]byte, 8192)
	var tam uint32
	st, _, _ := procNtQueryInformationProc.Call(uintptr(h), processCommandLineInformation,
		uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), uintptr(unsafe.Pointer(&tam)))
	if st != 0 {
		return nil
	}
	// UNICODE_STRING { USHORT Length; USHORT MaximumLength; PWSTR Buffer; }
	comprimento := *(*uint16)(unsafe.Pointer(&buf[0]))
	ptr := *(*uintptr)(unsafe.Pointer(&buf[8]))
	if comprimento == 0 || ptr == 0 {
		return nil
	}
	texto := unsafe.Slice((*uint16)(unsafe.Pointer(ptr)), comprimento/2)
	cmd := append(append([]uint16{}, texto...), 0)
	var argc int32
	argvPtr, _, _ := procCommandLineToArgvW.Call(uintptr(unsafe.Pointer(&cmd[0])), uintptr(unsafe.Pointer(&argc)))
	if argvPtr == 0 {
		return nil
	}
	defer procLocalFree.Call(argvPtr)
	ponteiros := unsafe.Slice((**uint16)(unsafe.Pointer(argvPtr)), argc)
	argv := make([]string, 0, argc)
	for _, p := range ponteiros {
		argv = append(argv, syscall.UTF16ToString(unsafe.Slice(p, 32768)))
		if len(argv) == 2 {
			break
		}
	}
	return argv
}

func (d *detector) hashArquivo(caminho string) string {
	info, err := os.Stat(caminho)
	if err != nil {
		return ""
	}
	k := chaveHash{strings.ToLower(caminho), info.Size(), info.ModTime().UnixNano()}
	if h, ok := d.cache[k]; ok {
		return h
	}
	f, err := os.Open(caminho)
	if err != nil {
		return ""
	}
	defer f.Close()
	h := sha256.New()
	if _, err := io.Copy(h, f); err != nil {
		return ""
	}
	valor := hex.EncodeToString(h.Sum(nil))
	d.cache[k] = valor
	return valor
}

func (d *detector) varrer() []achado {
	var achados []achado
	snap, err := syscall.CreateToolhelp32Snapshot(syscall.TH32CS_SNAPPROCESS, 0)
	if err != nil {
		return nil
	}
	defer syscall.CloseHandle(snap)
	var pe syscall.ProcessEntry32
	pe.Size = uint32(unsafe.Sizeof(pe))
	atuais := map[uint32]bool{}
	for err = syscall.Process32First(snap, &pe); err == nil; err = syscall.Process32Next(snap, &pe) {
		pid := pe.ProcessID
		if pid == 0 {
			continue
		}
		nome := syscall.UTF16ToString(pe.ExeFile[:])
		atuais[pid] = true
		if anterior, ok := d.vistos[pid]; ok && anterior == nome {
			continue
		}
		d.vistos[pid] = nome
		candidatos := map[string]bool{base(nome): true}
		exe := ""
		var argv []string
		if h, err := syscall.OpenProcess(processQueryLimitedInformation, false, pid); err == nil {
			exe = caminhoExe(h)
			argv = linhaDeComando(h)
			syscall.CloseHandle(h)
		}
		if exe != "" {
			candidatos[base(exe)] = true
		}
		if len(argv) > 0 && argv[0] != "" {
			a0 := base(argv[0])
			candidatos[a0] = true
			if len(argv) > 1 && argv[1] != "" && (interpretadores[a0] || interpretadores[base(nome)]) {
				candidatos[strings.TrimSuffix(base(argv[1]), ".py")] = true
				candidatos[base(argv[1])] = true
			}
		}
		acerto := ""
		for c := range candidatos {
			if d.nomes[c] && (acerto == "" || c < acerto) {
				acerto = c
			}
		}
		if acerto != "" {
			achados = append(achados, achado{"processo", acerto, int(pid)})
		} else if exe != "" && len(d.hashes) > 0 {
			if h := d.hashArquivo(exe); h != "" && d.hashes[h] {
				achados = append(achados, achado{"hash", h[:12], int(pid)})
			}
		}
	}
	for pid := range d.vistos {
		if !atuais[pid] {
			delete(d.vistos, pid)
		}
	}

	abertas := map[int]bool{}
	for _, familia := range []uintptr{afInet, afInet6} {
		for _, p := range portasEmEscuta(familia) {
			if d.portas[p] {
				abertas[p] = true
			}
		}
	}
	for p := range abertas {
		if !d.abertas[p] {
			achados = append(achados, achado{"porta", strconv.Itoa(p), 0})
		}
	}
	d.abertas = abertas
	return achados
}

var bufTcp = make([]byte, 64*1024)

func portasEmEscuta(familia uintptr) []int {
	tam := uint32(len(bufTcp))
	r, _, _ := procGetExtendedTcpTable.Call(uintptr(unsafe.Pointer(&bufTcp[0])), uintptr(unsafe.Pointer(&tam)), 0,
		familia, tcpTableOwnerPidListener, 0)
	if r == 122 { // ERROR_INSUFFICIENT_BUFFER
		bufTcp = make([]byte, tam+4096)
		tam = uint32(len(bufTcp))
		r, _, _ = procGetExtendedTcpTable.Call(uintptr(unsafe.Pointer(&bufTcp[0])), uintptr(unsafe.Pointer(&tam)), 0,
			familia, tcpTableOwnerPidListener, 0)
	}
	if r != 0 {
		return nil
	}
	n := *(*uint32)(unsafe.Pointer(&bufTcp[0]))
	linha, porta := 24, 8 // MIB_TCPROW_OWNER_PID: estado, end. local, PORTA local, ...
	if familia == afInet6 {
		linha, porta = 56, 20 // MIB_TCP6ROW_OWNER_PID: end. local[16], escopo, PORTA local, ...
	}
	var portas []int
	for i := 0; i < int(n); i++ {
		off := 4 + i*linha + porta
		if off+4 > len(bufTcp) {
			break
		}
		v := *(*uint32)(unsafe.Pointer(&bufTcp[off]))
		portas = append(portas, int((v&0xff)<<8|(v>>8)&0xff)) // ordem de rede → número
	}
	return portas
}

var saida = bufio.NewWriter(os.Stdout)

func emitir(a achado) {
	linha, _ := json.Marshal(map[string]any{"ts_ns": time.Now().UnixNano(), "tipo": a.tipo, "valor": a.valor, "pid": a.pid})
	saida.Write(linha)
	saida.WriteByte('\n')
	saida.Flush()
}

func main() {
	lista := flag.String("lista", "", "arquivo da lista")
	intervaloMs := flag.Int("intervalo-ms", 1000, "intervalo entre rondas")
	bench := flag.Int("bench", 0, "rondas seguidas para medir")
	flag.Parse()
	d := carregarLista(*lista)

	inicio := time.Now()
	iniciais := d.varrer()
	frio := float64(time.Since(inicio).Nanoseconds()) / 1e6

	if *bench > 0 {
		tempos := make([]float64, 0, *bench)
		soma := 0.0
		for i := 0; i < *bench; i++ {
			t := time.Now()
			d.varrer()
			ms := float64(time.Since(t).Nanoseconds()) / 1e6
			tempos = append(tempos, ms)
			soma += ms
		}
		sort.Float64s(tempos)
		n := len(tempos)
		mediana := tempos[n/2]
		if n%2 == 0 {
			mediana = (tempos[n/2-1] + tempos[n/2]) / 2
		}
		linha, _ := json.Marshal(map[string]any{"frio_ms": frio, "mediana_ms": mediana,
			"p95_ms": tempos[int(float64(n)*0.95)-1], "media_ms": soma / float64(n), "n": n})
		fmt.Println(string(linha))
		return
	}

	linha, _ := json.Marshal(map[string]any{"pronto": true, "ts_ns": time.Now().UnixNano(), "frio_ms": frio})
	saida.Write(linha)
	saida.WriteByte('\n')
	saida.Flush()
	for _, a := range iniciais {
		emitir(a)
	}
	intervalo := time.Duration(*intervaloMs) * time.Millisecond
	for {
		time.Sleep(intervalo)
		for _, a := range d.varrer() {
			emitir(a)
		}
	}
}
