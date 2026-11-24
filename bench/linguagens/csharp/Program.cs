// Detector de referência em C# (.NET, só biblioteca padrão).
// Mesma especificação das outras versões: ver ../python/detector.py.
// O .NET não expõe dev/inode; o cache do hash usa (caminho real, tamanho, data de modificação).
using System.Diagnostics;
using System.Security.Cryptography;
using System.Text;

var INTERP = new HashSet<string> { "python", "python3", "node", "java", "bash", "sh" };
string? lista = null;
int intervaloMs = 1000, bench = 0;
for (int i = 0; i + 1 < args.Length; i++)
{
    switch (args[i])
    {
        case "--lista": lista = args[++i]; break;
        case "--intervalo-ms": intervaloMs = int.Parse(args[++i]); break;
        case "--bench": bench = int.Parse(args[++i]); break;
    }
}

var nomes = new HashSet<string>();
var hashes = new HashSet<string>();
var portas = new HashSet<int>();
foreach (var bruta in File.ReadAllLines(lista!))
{
    var linha = bruta.Trim();
    if (linha.Length == 0 || linha.StartsWith('#') || !linha.Contains(':')) continue;
    var p = linha.Split(':', 2);
    if (p[0] == "nome") nomes.Add(p[1].ToLowerInvariant());
    else if (p[0] == "hash") hashes.Add(p[1].ToLowerInvariant());
    else if (p[0] == "porta") portas.Add(int.Parse(p[1]));
}
var vistos = new Dictionary<int, string>();
var cache = new Dictionary<(string, long, long), string>();
var abertas = new HashSet<int>();

static string Base(string s)
{
    if (s.EndsWith(" (deleted)")) s = s[..^10];
    return s[(s.LastIndexOf('/') + 1)..].ToLowerInvariant();
}

static long AgoraNs() => (DateTime.UtcNow.Ticks - DateTime.UnixEpoch.Ticks) * 100;

string? HashExe(int pid, string exe)
{
    var caminho = $"/proc/{pid}/exe";
    try
    {
        (string, long, long)? k = null;
        if (!exe.EndsWith(" (deleted)"))
        {
            var info = new FileInfo(exe);
            k = (exe, info.Length, info.LastWriteTimeUtc.Ticks);
            if (cache.TryGetValue(k.Value, out var v)) return v;
        }
        using var f = File.OpenRead(caminho);
        var h = Convert.ToHexStringLower(SHA256.HashData(f));
        if (k is not null) cache[k.Value] = h;
        return h;
    }
    catch { return null; }
}

List<(string, string, int)> Varrer()
{
    var achados = new List<(string, string, int)>();
    var atuais = new HashSet<int>();
    foreach (var pasta in Directory.EnumerateDirectories("/proc"))
    {
        var nome = pasta[6..];
        if (nome.Length == 0 || !char.IsAsciiDigit(nome[0])) continue;
        int pid = int.Parse(nome);
        string exe = "";
        try { exe = File.ResolveLinkTarget(pasta + "/exe", false)?.FullName ?? ""; } catch { }
        string comm;
        try { comm = File.ReadAllText(pasta + "/comm").Trim(); } catch { continue; }
        atuais.Add(pid);
        var chave = comm + "\u0001" + exe;
        if (vistos.TryGetValue(pid, out var antes) && antes == chave) continue;
        vistos[pid] = chave;
        var commMin = comm.ToLowerInvariant();
        var cand = new HashSet<string> { commMin };
        if (exe.Length > 0) cand.Add(Base(exe));
        try
        {
            var argv = Encoding.UTF8.GetString(File.ReadAllBytes(pasta + "/cmdline")).Split('\0');
            if (argv.Length > 0 && argv[0].Length > 0)
            {
                var a0 = Base(argv[0]);
                cand.Add(a0);
                if (argv.Length > 1 && argv[1].Length > 0 && (INTERP.Contains(a0) || INTERP.Contains(commMin)))
                    cand.Add(Base(argv[1]));
            }
        }
        catch { }
        string? acerto = null;
        foreach (var c in cand)
            if (nomes.Contains(c) && (acerto is null || string.CompareOrdinal(c, acerto) < 0)) acerto = c;
        if (acerto is not null) achados.Add(("processo", acerto, pid));
        else if (exe.Length > 0 && hashes.Count > 0)
        {
            var h = HashExe(pid, exe);
            if (h is not null && hashes.Contains(h)) achados.Add(("hash", h[..12], pid));
        }
    }
    foreach (var pid in vistos.Keys.Where(p => !atuais.Contains(p)).ToList()) vistos.Remove(pid);

    var novas = new HashSet<int>();
    foreach (var arq in new[] { "/proc/net/tcp", "/proc/net/tcp6" })
    {
        string[] linhas;
        try { linhas = File.ReadAllLines(arq); } catch { continue; }
        for (int i = 1; i < linhas.Length; i++)
        {
            var c = linhas[i].Split(' ', StringSplitOptions.RemoveEmptyEntries);
            if (c.Length < 4 || c[3] != "0A") continue;
            int p = Convert.ToInt32(c[1][(c[1].LastIndexOf(':') + 1)..], 16);
            if (portas.Contains(p)) novas.Add(p);
        }
    }
    foreach (var p in novas) if (!abertas.Contains(p)) achados.Add(("porta", p.ToString(), 0));
    abertas = novas;
    return achados;
}

var saida = new StreamWriter(Console.OpenStandardOutput()) { AutoFlush = true };
void Emitir((string tipo, string valor, int pid) a) =>
    saida.Write($"{{\"ts_ns\": {AgoraNs()}, \"tipo\": \"{a.tipo}\", \"valor\": \"{a.valor}\", \"pid\": {a.pid}}}\n");

var sw = Stopwatch.StartNew();
var iniciais = Varrer();
double frio = sw.Elapsed.TotalMilliseconds;
if (bench > 0)
{
    var t = new double[bench];
    for (int i = 0; i < bench; i++)
    {
        var a = Stopwatch.GetTimestamp();
        Varrer();
        t[i] = Stopwatch.GetElapsedTime(a).TotalMilliseconds;
    }
    double media = t.Average();
    Array.Sort(t);
    double med = bench % 2 == 1 ? t[bench / 2] : (t[bench / 2 - 1] + t[bench / 2]) / 2;
    var ci = System.Globalization.CultureInfo.InvariantCulture;
    saida.Write(string.Format(ci, "{{\"frio_ms\": {0}, \"mediana_ms\": {1}, \"p95_ms\": {2}, \"media_ms\": {3}, \"n\": {4}}}\n",
        frio, med, t[(int)(bench * 0.95) - 1], media, bench));
    return;
}
saida.Write(string.Format(System.Globalization.CultureInfo.InvariantCulture,
    "{{\"pronto\": true, \"ts_ns\": {0}, \"frio_ms\": {1}}}\n", AgoraNs(), frio));
foreach (var a in iniciais) Emitir(a);
while (true)
{
    Thread.Sleep(intervaloMs);
    foreach (var a in Varrer()) Emitir(a);
}
