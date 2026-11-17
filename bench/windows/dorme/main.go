// Programa inofensivo que só dorme N segundos. O teste copia ele com nomes
// "proibidos" (ollama.exe) ou com bytes extras no fim (hash único, nome inocente).
package main

import (
	"os"
	"strconv"
	"time"
)

func main() {
	s := 30
	if len(os.Args) > 1 {
		if v, err := strconv.Atoi(os.Args[1]); err == nil {
			s = v
		}
	}
	time.Sleep(time.Duration(s) * time.Second)
}
