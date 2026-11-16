// Detector de referência em Go (só biblioteca padrão).
// Mesma especificação das versões em Python e Rust: ver ../python/detector.py.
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
)

var interpretadores = map[string]bool{"python": true, "python3": true, "node": true, "java": true, "bash": true, "sh": true}

type chaveHash struct {
	dev, ino     uint64
	size, mtimeN int64
}

type achado struct {
	tipo, valor string
	pid         int
}

type detector struct {
	nomes, hashes map[string]bool
	portas        map[int]bool
	vistos        map[int]string
	cache         map[chaveHash]string
	abertas       map[int]bool
}

func base(s string) string {
	return strings.ToLower(filepath.Base(strings.TrimSuffix(s, " (deleted)")))
}

func carregarLista(caminho string) *detector {
	d := &detector{nomes: map[string]bool{}, hashes: map[string]bool{}, portas: map[int]bool{},
		vistos: map[int]string{}, cache: map[chaveHash]string{}, abertas: map[int]bool{}}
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

func (d *detector) hashExe(pid int) string {
	caminho := "/proc/" + strconv.Itoa(pid) + "/exe"
	var st syscall.Stat_t
	if syscall.Stat(caminho, &st) != nil {
		return ""
	}
	k := chaveHash{uint64(st.Dev), st.Ino, st.Size, st.Mtim.Nano()}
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
	entradas, _ := os.ReadDir("/proc")
	atuais := make(map[int]bool, len(entradas))
	for _, e := range entradas {
		pid, err := strconv.Atoi(e.Name())
		if err != nil {
			continue
		}
		pasta := "/proc/" + e.Name()
		exe, _ := os.Readlink(pasta + "/exe")
		commB, err := os.ReadFile(pasta + "/comm")
		if err != nil {
			continue
		}
		comm := strings.TrimSpace(string(commB))
		atuais[pid] = true
		chave := comm + "\x00" + exe
		if anterior, ok := d.vistos[pid]; ok && anterior == chave {
			continue
		}
		d.vistos[pid] = chave
		candidatos := map[string]bool{strings.ToLower(comm): true}
		if exe != "" {
			candidatos[base(exe)] = true
		}
		if cmd, err := os.ReadFile(pasta + "/cmdline"); err == nil && len(cmd) > 0 {
			argv := strings.Split(string(cmd), "\x00")
			if argv[0] != "" {
				a0 := base(argv[0])
				candidatos[a0] = true
				if len(argv) > 1 && argv[1] != "" && (interpretadores[a0] || interpretadores[strings.ToLower(comm)]) {
					candidatos[base(argv[1])] = true
				}
			}
		}
		acerto := ""
		for c := range candidatos {
			if d.nomes[c] && (acerto == "" || c < acerto) {
				acerto = c
			}
		}
		if acerto != "" {
			achados = append(achados, achado{"processo", acerto, pid})
		} else if exe != "" && len(d.hashes) > 0 {
			if h := d.hashExe(pid); h != "" && d.hashes[h] {
				achados = append(achados, achado{"hash", h[:12], pid})
			}
		}
	}
	for pid := range d.vistos {
		if !atuais[pid] {
			delete(d.vistos, pid)
		}
	}

	abertas := map[int]bool{}
	for _, caminho := range []string{"/proc/net/tcp", "/proc/net/tcp6"} {
		b, err := os.ReadFile(caminho)
		if err != nil {
			continue
		}
		linhas := strings.Split(string(b), "\n")
		for _, l := range linhas[1:] {
			campos := strings.Fields(l)
			if len(campos) < 4 || campos[3] != "0A" {
				continue
			}
			i := strings.LastIndexByte(campos[1], ':')
			p, err := strconv.ParseInt(campos[1][i+1:], 16, 32)
			if err == nil && d.portas[int(p)] {
				abertas[int(p)] = true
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
