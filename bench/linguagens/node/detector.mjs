// Detector de referência em JavaScript (Node.js, só biblioteca padrão).
// Mesma especificação das outras versões: ver ../python/detector.py.
import { createHash } from "node:crypto";
import fs from "node:fs";

const INTERP = new Set(["python", "python3", "node", "java", "bash", "sh"]);

function base(s) {
  if (s.endsWith(" (deleted)")) s = s.slice(0, -10);
  return s.slice(s.lastIndexOf("/") + 1).toLowerCase();
}

function agoraNs() {
  return BigInt(Math.round((performance.timeOrigin + performance.now()) * 1e6));
}

class Detector {
  constructor(caminho) {
    this.nomes = new Set();
    this.hashes = new Set();
    this.portas = new Set();
    this.vistos = new Map();
    this.cache = new Map();
    this.abertas = new Set();
    for (let linha of fs.readFileSync(caminho, "utf8").split("\n")) {
      linha = linha.trim();
      if (!linha || linha.startsWith("#") || !linha.includes(":")) continue;
      const i = linha.indexOf(":");
      const tipo = linha.slice(0, i), valor = linha.slice(i + 1);
      if (tipo === "nome") this.nomes.add(valor.toLowerCase());
      else if (tipo === "hash") this.hashes.add(valor.toLowerCase());
      else if (tipo === "porta") this.portas.add(Number(valor));
    }
  }

  hashExe(pid) {
    const caminho = `/proc/${pid}/exe`;
    try {
      const st = fs.statSync(caminho, { bigint: true });
      const k = `${st.dev}:${st.ino}:${st.size}:${st.mtimeNs}`;
      let v = this.cache.get(k);
      if (v) return v;
      const h = createHash("sha256");
      const fd = fs.openSync(caminho, "r");
      const buf = Buffer.allocUnsafe(1 << 16);
      let n;
      try {
        while ((n = fs.readSync(fd, buf, 0, buf.length, null)) > 0) h.update(buf.subarray(0, n));
      } finally {
        fs.closeSync(fd);
      }
      v = h.digest("hex");
      this.cache.set(k, v);
      return v;
    } catch {
      return null;
    }
  }

  varrer() {
    const achados = [];
    const atuais = new Set();
    for (const nome of fs.readdirSync("/proc")) {
      const c0 = nome.charCodeAt(0);
      if (c0 < 48 || c0 > 57) continue;
      const pid = Number(nome);
      const pasta = "/proc/" + nome;
      let exe = "";
      try { exe = fs.readlinkSync(pasta + "/exe"); } catch {}
      let comm;
      try { comm = fs.readFileSync(pasta + "/comm", "utf8").trim(); } catch { continue; }
      atuais.add(pid);
      const chave = comm + "\u0001" + exe;
      if (this.vistos.get(pid) === chave) continue;
      this.vistos.set(pid, chave);
      const commMin = comm.toLowerCase();
      const cand = new Set([commMin]);
      if (exe) cand.add(base(exe));
      try {
        const argv = fs.readFileSync(pasta + "/cmdline", "utf8").split("\0");
        if (argv.length && argv[0]) {
          const a0 = base(argv[0]);
          cand.add(a0);
          if (argv.length > 1 && argv[1] && (INTERP.has(a0) || INTERP.has(commMin))) cand.add(base(argv[1]));
        }
      } catch {}
      let acerto = null;
      for (const c of cand) if (this.nomes.has(c) && (acerto === null || c < acerto)) acerto = c;
      if (acerto) achados.push(["processo", acerto, pid]);
      else if (exe && this.hashes.size) {
        const h = this.hashExe(pid);
        if (h && this.hashes.has(h)) achados.push(["hash", h.slice(0, 12), pid]);
      }
    }
    for (const pid of this.vistos.keys()) if (!atuais.has(pid)) this.vistos.delete(pid);

    const novas = new Set();
    for (const arq of ["/proc/net/tcp", "/proc/net/tcp6"]) {
      let texto;
      try { texto = fs.readFileSync(arq, "utf8"); } catch { continue; }
      const linhas = texto.split("\n");
      for (let i = 1; i < linhas.length; i++) {
        const c = linhas[i].trim().split(/\s+/);
        if (c.length < 4 || c[3] !== "0A") continue;
        const p = parseInt(c[1].slice(c[1].lastIndexOf(":") + 1), 16);
        if (this.portas.has(p)) novas.add(p);
      }
    }
    for (const p of novas) if (!this.abertas.has(p)) achados.push(["porta", String(p), 0]);
    this.abertas = novas;
    return achados;
  }
}

function emitir([tipo, valor, pid]) {
  process.stdout.write(`{"ts_ns": ${agoraNs()}, "tipo": "${tipo}", "valor": "${valor}", "pid": ${pid}}\n`);
}

const args = process.argv.slice(2);
const opc = { lista: null, intervalo: 1000, bench: 0 };
for (let i = 0; i + 1 < args.length; i++) {
  if (args[i] === "--lista") opc.lista = args[++i];
  else if (args[i] === "--intervalo-ms") opc.intervalo = Number(args[++i]);
  else if (args[i] === "--bench") opc.bench = Number(args[++i]);
}
const d = new Detector(opc.lista);
const t0 = performance.now();
const iniciais = d.varrer();
const frio = performance.now() - t0;
if (opc.bench > 0) {
  const t = [];
  for (let i = 0; i < opc.bench; i++) {
    const a = performance.now();
    d.varrer();
    t.push(performance.now() - a);
  }
  const media = t.reduce((x, y) => x + y, 0) / t.length;
  t.sort((x, y) => x - y);
  const n = t.length;
  const med = n % 2 ? t[n >> 1] : (t[n / 2 - 1] + t[n / 2]) / 2;
  console.log(JSON.stringify({ frio_ms: frio, mediana_ms: med, p95_ms: t[Math.floor(n * 0.95) - 1], media_ms: media, n }));
} else {
  process.stdout.write(`{"pronto": true, "ts_ns": ${agoraNs()}, "frio_ms": ${frio}}\n`);
  iniciais.forEach(emitir);
  const ronda = () => { d.varrer().forEach(emitir); setTimeout(ronda, opc.intervalo); };
  setTimeout(ronda, opc.intervalo);
}
