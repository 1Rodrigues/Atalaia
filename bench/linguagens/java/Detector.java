// Detector de referência em Java (só biblioteca padrão).
// Mesma especificação das outras versões: ver ../python/detector.py.
// Compilar: javac -d . Detector.java    Rodar: java -cp . Detector --lista lista.txt
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;

public class Detector {
    static final Set<String> INTERP = Set.of("python", "python3", "node", "java", "bash", "sh");
    record ChaveHash(Object dev, Object ino, long size, Object mtime) {}
    record Achado(String tipo, String valor, int pid) {}

    final Set<String> nomes = new HashSet<>(), hashes = new HashSet<>();
    final Set<Integer> portas = new HashSet<>();
    final Map<Integer, String> vistos = new HashMap<>();
    final Map<ChaveHash, String> cache = new HashMap<>();
    Set<Integer> abertas = new HashSet<>();

    static String base(String s) {
        if (s.endsWith(" (deleted)")) s = s.substring(0, s.length() - 10);
        int i = s.lastIndexOf('/');
        return (i >= 0 ? s.substring(i + 1) : s).toLowerCase();
    }

    Detector(String caminho) throws IOException {
        for (String linha : Files.readAllLines(Path.of(caminho))) {
            linha = linha.trim();
            if (linha.isEmpty() || linha.startsWith("#") || !linha.contains(":")) continue;
            String[] p = linha.split(":", 2);
            switch (p[0]) {
                case "nome" -> nomes.add(p[1].toLowerCase());
                case "hash" -> hashes.add(p[1].toLowerCase());
                case "porta" -> portas.add(Integer.parseInt(p[1]));
                default -> {}
            }
        }
    }

    String hashExe(int pid) {
        Path caminho = Path.of("/proc/" + pid + "/exe");
        try {
            Map<String, Object> a = Files.readAttributes(caminho, "unix:dev,ino,size,lastModifiedTime");
            ChaveHash k = new ChaveHash(a.get("dev"), a.get("ino"), (Long) a.get("size"), a.get("lastModifiedTime"));
            String v = cache.get(k);
            if (v != null) return v;
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            try (InputStream in = Files.newInputStream(caminho)) {
                byte[] buf = new byte[1 << 16];
                int n;
                while ((n = in.read(buf)) > 0) md.update(buf, 0, n);
            }
            v = HexFormat.of().formatHex(md.digest());
            cache.put(k, v);
            return v;
        } catch (Exception e) {
            return null;
        }
    }

    List<Achado> varrer() {
        List<Achado> achados = new ArrayList<>();
        Set<Integer> atuais = new HashSet<>();
        File[] entradas = new File("/proc").listFiles();
        if (entradas != null) for (File e : entradas) {
            String nome = e.getName();
            if (nome.isEmpty() || !Character.isDigit(nome.charAt(0))) continue;
            int pid = Integer.parseInt(nome);
            String pasta = "/proc/" + nome;
            String exe;
            try { exe = Files.readSymbolicLink(Path.of(pasta, "exe")).toString(); } catch (Exception x) { exe = ""; }
            String comm;
            try { comm = new String(Files.readAllBytes(Path.of(pasta, "comm")), StandardCharsets.UTF_8).trim(); }
            catch (Exception x) { continue; }
            atuais.add(pid);
            String chave = comm + "\u0001" + exe;
            if (chave.equals(vistos.get(pid))) continue;
            vistos.put(pid, chave);
            String commMin = comm.toLowerCase();
            Set<String> cand = new HashSet<>();
            cand.add(commMin);
            if (!exe.isEmpty()) cand.add(base(exe));
            try {
                String[] argv = new String(Files.readAllBytes(Path.of(pasta, "cmdline")), StandardCharsets.UTF_8).split("\0", -1);
                if (argv.length > 0 && !argv[0].isEmpty()) {
                    String a0 = base(argv[0]);
                    cand.add(a0);
                    if (argv.length > 1 && !argv[1].isEmpty() && (INTERP.contains(a0) || INTERP.contains(commMin)))
                        cand.add(base(argv[1]));
                }
            } catch (Exception x) { /* processo saiu */ }
            String acerto = null;
            for (String c : cand) if (nomes.contains(c) && (acerto == null || c.compareTo(acerto) < 0)) acerto = c;
            if (acerto != null) achados.add(new Achado("processo", acerto, pid));
            else if (!exe.isEmpty() && !hashes.isEmpty()) {
                String h = hashExe(pid);
                if (h != null && hashes.contains(h)) achados.add(new Achado("hash", h.substring(0, 12), pid));
            }
        }
        vistos.keySet().retainAll(atuais);

        Set<Integer> novas = new HashSet<>();
        for (String arq : new String[]{"/proc/net/tcp", "/proc/net/tcp6"}) {
            try (BufferedReader r = Files.newBufferedReader(Path.of(arq))) {
                r.readLine();
                String l;
                while ((l = r.readLine()) != null) {
                    String[] c = l.trim().split("\\s+");
                    if (c.length < 4 || !c[3].equals("0A")) continue;
                    int p = Integer.parseInt(c[1].substring(c[1].lastIndexOf(':') + 1), 16);
                    if (portas.contains(p)) novas.add(p);
                }
            } catch (Exception x) { /* sem IPv6 */ }
        }
        for (int p : novas) if (!abertas.contains(p)) achados.add(new Achado("porta", Integer.toString(p), 0));
        abertas = novas;
        return achados;
    }

    static long agoraNs() {
        java.time.Instant t = java.time.Instant.now();
        return t.getEpochSecond() * 1_000_000_000L + t.getNano();
    }

    static void emitir(PrintStream out, Achado a) {
        out.println("{\"ts_ns\": " + agoraNs() + ", \"tipo\": \"" + a.tipo() + "\", \"valor\": \"" + a.valor()
                + "\", \"pid\": " + a.pid() + "}");
        out.flush();
    }

    public static void main(String[] args) throws Exception {
        String lista = null;
        int intervaloMs = 1000, bench = 0;
        for (int i = 0; i + 1 < args.length; i++) {
            switch (args[i]) {
                case "--lista" -> lista = args[++i];
                case "--intervalo-ms" -> intervaloMs = Integer.parseInt(args[++i]);
                case "--bench" -> bench = Integer.parseInt(args[++i]);
                default -> {}
            }
        }
        Detector d = new Detector(lista);
        PrintStream out = new PrintStream(new FileOutputStream(FileDescriptor.out), false, StandardCharsets.UTF_8);
        long t0 = System.nanoTime();
        List<Achado> iniciais = d.varrer();
        double frio = (System.nanoTime() - t0) / 1e6;
        if (bench > 0) {
            double[] t = new double[bench];
            double soma = 0;
            for (int i = 0; i < bench; i++) {
                long a = System.nanoTime();
                d.varrer();
                t[i] = (System.nanoTime() - a) / 1e6;
                soma += t[i];
            }
            Arrays.sort(t);
            double med = bench % 2 == 1 ? t[bench / 2] : (t[bench / 2 - 1] + t[bench / 2]) / 2;
            out.println("{\"frio_ms\": " + frio + ", \"mediana_ms\": " + med + ", \"p95_ms\": " + t[(int) (bench * 0.95) - 1]
                    + ", \"media_ms\": " + soma / bench + ", \"n\": " + bench + "}");
            out.flush();
            return;
        }
        out.println("{\"pronto\": true, \"ts_ns\": " + agoraNs() + ", \"frio_ms\": " + frio + "}");
        out.flush();
        for (Achado a : iniciais) emitir(out, a);
        while (true) {
            Thread.sleep(intervaloMs);
            for (Achado a : d.varrer()) emitir(out, a);
        }
    }
}
