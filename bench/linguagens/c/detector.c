// Detector de referência em C (libc + OpenSSL para o SHA-256).
// Mesma especificação das outras versões: ver ../python/detector.py.
// Compilar: cc -O2 -o detector-c detector.c -lcrypto
#define _GNU_SOURCE
#include <ctype.h>
#include <dirent.h>
#include <fcntl.h>
#include <openssl/evp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define MAXL 1024
#define NB 16384

static const char *INTERP[] = {"python", "python3", "node", "java", "bash", "sh", NULL};
static char *nomes[MAXL], *hashes[MAXL];
static int n_nomes, n_hashes, portas[64], n_portas;
static int abertas[64], n_abertas;
static unsigned rodada;

typedef struct Visto { int pid; unsigned marca; char *chave; struct Visto *prox; } Visto;
typedef struct Cache { dev_t dev; ino_t ino; off_t size; long ms, mns; char hex[65]; struct Cache *prox; } Cache;
static Visto *vistos[NB];
static Cache *cache[NB];

typedef struct { const char *tipo; char valor[80]; int pid; } Achado;
static Achado achados[4096];
static int n_achados;

static uint64_t agora_ns(clockid_t c) {
    struct timespec t;
    clock_gettime(c, &t);
    return (uint64_t)t.tv_sec * 1000000000ull + t.tv_nsec;
}

static void minusculas(char *s) { for (; *s; s++) *s = tolower((unsigned char)*s); }

static void base(const char *s, char *out, size_t n) {
    char tmp[4096];
    snprintf(tmp, sizeof tmp, "%s", s);
    size_t l = strlen(tmp), sfx = strlen(" (deleted)");
    if (l >= sfx && strcmp(tmp + l - sfx, " (deleted)") == 0) tmp[l - sfx] = 0;
    char *b = strrchr(tmp, '/');
    snprintf(out, n, "%s", b ? b + 1 : tmp);
    minusculas(out);
}

static int na_lista(char **lista, int n, const char *s) {
    for (int i = 0; i < n; i++) if (strcmp(lista[i], s) == 0) return 1;
    return 0;
}

static void carregar(const char *caminho) {
    FILE *f = fopen(caminho, "r");
    if (!f) { perror("lista"); exit(2); }
    char linha[512];
    while (fgets(linha, sizeof linha, f)) {
        linha[strcspn(linha, "\r\n")] = 0;
        char *v = strchr(linha, ':');
        if (!v || linha[0] == '#') continue;
        *v++ = 0;
        minusculas(v);
        if (!strcmp(linha, "nome") && n_nomes < MAXL) nomes[n_nomes++] = strdup(v);
        else if (!strcmp(linha, "hash") && n_hashes < MAXL) hashes[n_hashes++] = strdup(v);
        else if (!strcmp(linha, "porta") && n_portas < 64) portas[n_portas++] = atoi(v);
    }
    fclose(f);
}

static const char *hash_exe(int pid) {
    char caminho[64];
    snprintf(caminho, sizeof caminho, "/proc/%d/exe", pid);
    struct stat st;
    if (stat(caminho, &st) != 0) return NULL;
    unsigned b = (unsigned)((st.st_ino * 2654435761u) ^ st.st_size) % NB;
    for (Cache *c = cache[b]; c; c = c->prox)
        if (c->dev == st.st_dev && c->ino == st.st_ino && c->size == st.st_size &&
            c->ms == st.st_mtim.tv_sec && c->mns == st.st_mtim.tv_nsec) return c->hex;
    int fd = open(caminho, O_RDONLY);
    if (fd < 0) return NULL;
    EVP_MD_CTX *ctx = EVP_MD_CTX_new();
    EVP_DigestInit_ex(ctx, EVP_sha256(), NULL);
    static unsigned char buf[1 << 16];
    ssize_t n;
    while ((n = read(fd, buf, sizeof buf)) > 0) EVP_DigestUpdate(ctx, buf, n);
    close(fd);
    unsigned char md[32];
    EVP_DigestFinal_ex(ctx, md, NULL);
    EVP_MD_CTX_free(ctx);
    if (n < 0) return NULL;
    Cache *c = calloc(1, sizeof *c);
    c->dev = st.st_dev; c->ino = st.st_ino; c->size = st.st_size;
    c->ms = st.st_mtim.tv_sec; c->mns = st.st_mtim.tv_nsec;
    for (int i = 0; i < 32; i++) sprintf(c->hex + 2 * i, "%02x", md[i]);
    c->prox = cache[b]; cache[b] = c;
    return c->hex;
}

static ssize_t ler(const char *caminho, char *buf, size_t n) {
    int fd = open(caminho, O_RDONLY);
    if (fd < 0) return -1;
    ssize_t total = 0, r;
    while (total < (ssize_t)n - 1 && (r = read(fd, buf + total, n - 1 - total)) > 0) total += r;
    close(fd);
    buf[total] = 0;
    return total;
}

static void achar(const char *tipo, const char *valor, int pid) {
    if (n_achados >= 4096) return;
    achados[n_achados].tipo = tipo;
    snprintf(achados[n_achados].valor, 80, "%s", valor);
    achados[n_achados++].pid = pid;
}

static void varrer(void) {
    n_achados = 0;
    rodada++;
    DIR *d = opendir("/proc");
    struct dirent *e;
    char pasta[64], caminho[96], exe[4096], comm[64], chave[4200], cmd[8192];
    while ((e = readdir(d))) {
        if (!isdigit((unsigned char)e->d_name[0])) continue;
        int pid = atoi(e->d_name);
        snprintf(pasta, sizeof pasta, "/proc/%s", e->d_name);
        snprintf(caminho, sizeof caminho, "%s/exe", pasta);
        ssize_t l = readlink(caminho, exe, sizeof exe - 1);
        exe[l > 0 ? l : 0] = 0;
        snprintf(caminho, sizeof caminho, "%s/comm", pasta);
        if (ler(caminho, comm, sizeof comm) < 0) continue;
        comm[strcspn(comm, "\n")] = 0;
        snprintf(chave, sizeof chave, "%s\x01%s", comm, exe);
        unsigned b = (unsigned)pid % NB;
        Visto *v = vistos[b];
        while (v && v->pid != pid) v = v->prox;
        if (v) {
            v->marca = rodada;
            if (!strcmp(v->chave, chave)) continue;
            free(v->chave);
            v->chave = strdup(chave);
        } else {
            v = calloc(1, sizeof *v);
            v->pid = pid; v->marca = rodada; v->chave = strdup(chave);
            v->prox = vistos[b]; vistos[b] = v;
        }
        char cand[4][256];
        int nc = 0;
        snprintf(cand[nc], 256, "%s", comm);
        minusculas(cand[nc++]);
        if (exe[0]) base(exe, cand[nc++], 256);
        snprintf(caminho, sizeof caminho, "%s/cmdline", pasta);
        ssize_t lc = ler(caminho, cmd, sizeof cmd);
        if (lc > 0 && cmd[0]) {
            base(cmd, cand[nc], 256);
            int interp = 0;
            for (int i = 0; INTERP[i]; i++)
                if (!strcmp(cand[nc], INTERP[i]) || !strcmp(cand[0], INTERP[i])) interp = 1;
            nc++;
            size_t l0 = strlen(cmd);
            if (interp && (ssize_t)l0 + 1 < lc && cmd[l0 + 1]) base(cmd + l0 + 1, cand[nc++], 256);
        }
        const char *melhor = NULL;
        for (int i = 0; i < nc; i++)
            if (na_lista(nomes, n_nomes, cand[i]) && (!melhor || strcmp(cand[i], melhor) < 0)) melhor = cand[i];
        if (melhor) achar("processo", melhor, pid);
        else if (exe[0] && n_hashes) {
            const char *h = hash_exe(pid);
            if (h && na_lista(hashes, n_hashes, h)) {
                char curto[13];
                snprintf(curto, sizeof curto, "%s", h);
                achar("hash", curto, pid);
            }
        }
    }
    closedir(d);
    for (int b = 0; b < NB; b++) {
        Visto **p = &vistos[b];
        while (*p) {
            if ((*p)->marca != rodada) { Visto *x = *p; *p = x->prox; free(x->chave); free(x); }
            else p = &(*p)->prox;
        }
    }

    int novas[64], n_novas = 0;
    const char *arquivos[] = {"/proc/net/tcp", "/proc/net/tcp6"};
    for (int a = 0; a < 2; a++) {
        FILE *f = fopen(arquivos[a], "r");
        if (!f) continue;
        char linha[512];
        if (!fgets(linha, sizeof linha, f)) { fclose(f); continue; }
        while (fgets(linha, sizeof linha, f)) {
            unsigned porta, estado;
            if (sscanf(linha, "%*d: %*[0-9A-Fa-f]:%X %*[0-9A-Fa-f]:%*X %X", &porta, &estado) != 2) continue;
            if (estado != 0x0A) continue;
            int quer = 0, ja = 0;
            for (int i = 0; i < n_portas; i++) if (portas[i] == (int)porta) quer = 1;
            for (int i = 0; i < n_novas; i++) if (novas[i] == (int)porta) ja = 1;
            if (quer && !ja && n_novas < 64) novas[n_novas++] = porta;
        }
        fclose(f);
    }
    for (int i = 0; i < n_novas; i++) {
        int antes = 0;
        for (int j = 0; j < n_abertas; j++) if (abertas[j] == novas[i]) antes = 1;
        if (!antes) { char s[16]; snprintf(s, sizeof s, "%d", novas[i]); achar("porta", s, 0); }
    }
    memcpy(abertas, novas, sizeof novas);
    n_abertas = n_novas;
}

static int cmp(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

static void emitir_todos(void) {
    for (int i = 0; i < n_achados; i++)
        printf("{\"ts_ns\": %llu, \"tipo\": \"%s\", \"valor\": \"%s\", \"pid\": %d}\n",
               (unsigned long long)agora_ns(CLOCK_REALTIME), achados[i].tipo, achados[i].valor, achados[i].pid);
    fflush(stdout);
}

int main(int argc, char **argv) {
    const char *lista = NULL;
    int intervalo_ms = 1000, bench = 0;
    for (int i = 1; i + 1 < argc; i++) {
        if (!strcmp(argv[i], "--lista")) lista = argv[++i];
        else if (!strcmp(argv[i], "--intervalo-ms")) intervalo_ms = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--bench")) bench = atoi(argv[++i]);
    }
    if (!lista) { fprintf(stderr, "uso: --lista arquivo\n"); return 2; }
    carregar(lista);
    uint64_t t0 = agora_ns(CLOCK_MONOTONIC);
    varrer();
    double frio = (agora_ns(CLOCK_MONOTONIC) - t0) / 1e6;
    if (bench > 0) {
        double *t = malloc(sizeof(double) * bench), soma = 0;
        for (int i = 0; i < bench; i++) {
            uint64_t a = agora_ns(CLOCK_MONOTONIC);
            varrer();
            t[i] = (agora_ns(CLOCK_MONOTONIC) - a) / 1e6;
            soma += t[i];
        }
        qsort(t, bench, sizeof(double), cmp);
        double med = bench % 2 ? t[bench / 2] : (t[bench / 2 - 1] + t[bench / 2]) / 2;
        printf("{\"frio_ms\": %f, \"mediana_ms\": %f, \"p95_ms\": %f, \"media_ms\": %f, \"n\": %d}\n",
               frio, med, t[(int)(bench * 0.95) - 1], soma / bench, bench);
        return 0;
    }
    printf("{\"pronto\": true, \"ts_ns\": %llu, \"frio_ms\": %f}\n", (unsigned long long)agora_ns(CLOCK_REALTIME), frio);
    emitir_todos();
    for (;;) {
        usleep(intervalo_ms * 1000);
        varrer();
        emitir_todos();
    }
}
