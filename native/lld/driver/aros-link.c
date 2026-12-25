/* Copyright (c) 2026 John Knipper
 * SPDX-License-Identifier: MIT
 *
 * aros-link: links an AROS program on AROS. It takes the arguments rustc or a makefile gives to "cc" for a link,
 * builds the command line clang's AROS driver builds for collect-aros, and runs collect-aros's own code in this
 * process. That code runs ld.lld twice (relocatable link, then the link with the symbol sets).
 *
 * With -shared it links a module that posixc's dlopen() loads: dlmodule-startup.o takes the place of the program
 * startup, and the symbols that --version-script= lists by name go into the table dlsym() searches (as core's
 * tools/dlmodule/dlmodule-link does on a development host).
 *
 * Environment:
 *   AROS_LINK_SDK      directory whose lib/ holds startup.o and the link libraries.
 *                      Default: "sdk" beside this program, or beside the drawer this program is in.
 *   AROS_LINK_LD       the linker. Default: "ld.lld" beside this program.
 *   AROS_LINK_THREADS  --threads= for the linker. Default: 1
 *   TMPDIR             intermediate files. Default: T:
 */
#define main collect_aros
#include "collect-aros.c"
#undef main
#include "aros-link.h"
#include "elf64.h"

#ifdef __AROS__
#include <proto/dos.h>
#include <proto/exec.h>
/* startup.o gives the program this much stack */
unsigned int __stack = 1024 * 1024;
#endif

static char *ld_path, *sdk_path;

char *aros_link_ld(void)
{
    return ld_path;
}

/* "a" + separator + "b" */
static char *join(const char *a, const char *b)
{
    size_t n = strlen(a);
    char *s = xmalloc(n + strlen(b) + 2);

    sprintf(s, n && a[n - 1] != ':' && a[n - 1] != '/' ? "%s/%s" : "%s%s", a, b);
    return s;
}

/* The directory of this program, NULL when it is not known. posix_spawn() gives a program its full file name and
 * the PROGDIR: of its caller (rustc's, for a linker); the Shell gives the name as typed and the right PROGDIR:. */
static char *program_directory(const char *arg0)
{
#ifdef __AROS__
    static char name[1024];
    BPTR lock = BNULL, dir;
    int known = 0;

    (void)arg0;
    if (GetProgramName((STRPTR)name, sizeof(name)) && strpbrk(name, ":/"))
        lock = Lock((CONST_STRPTR)name, SHARED_LOCK);
    if (lock != BNULL)
    {
        dir = ParentDir(lock);
        UnLock(lock);
        if (dir != BNULL)
        {
            known = NameFromLock(dir, (STRPTR)name, sizeof(name)) != 0;
            UnLock(dir);
        }
    }
    if (!known && (dir = GetProgramDir()) != BNULL)
        known = NameFromLock(dir, (STRPTR)name, sizeof(name)) != 0;
    return known ? name : NULL;
#else
    char *name = realpath(arg0, NULL), *slash = name ? strrchr(name, '/') : NULL;

    if (slash)
        *slash = '\0';
    return name;
#endif
}

/* The directory that holds the directory a, NULL when a is the root of a volume */
static char *parent(const char *a)
{
    char *s = strdup(a), *end = s ? strrchr(s, '/') : NULL;

    if (end == NULL)
    {
        if (s == NULL || (end = strchr(s, ':')) == NULL || end[1] == '\0')
            return NULL;
        end++;
    }
    *end = '\0';
    return s;
}

static void find_tools(const char *arg0)
{
    char *dir = program_directory(arg0), *up = dir ? parent(dir) : NULL, *probe = NULL;

    ld_path = getenv("AROS_LINK_LD");
    if (ld_path == NULL || !*ld_path)
        ld_path = dir ? join(dir, "ld.lld") : "ld.lld";
    sdk_path = getenv("AROS_LINK_SDK");
    if (sdk_path == NULL || !*sdk_path)
    {
        sdk_path = dir ? join(dir, "sdk") : "sdk";
        if (access(join(sdk_path, "lib/startup.o"), F_OK) != 0 && up != NULL)
        {
            char *second = join(up, "sdk");
            if (access(join(second, "lib/startup.o"), F_OK) == 0)
                sdk_path = second;
        }
    }
    probe = join(sdk_path, "lib/startup.o");
    if (access(probe, F_OK) != 0)
    {
        fprintf(stderr, "aros-link: no %s: set AROS_LINK_SDK to the directory that holds lib/startup.o\n", probe);
        exit(EXIT_FAILURE);
    }
    if (access(ld_path, F_OK) != 0)
    {
        fprintf(stderr, "aros-link: no linker %s: set AROS_LINK_LD\n", ld_path);
        exit(EXIT_FAILURE);
    }
}

typedef struct
{
    char **v;
    int n, size;
} List;

static void add(List *l, const char *s)
{
    if (l->n + 1 >= l->size)
    {
        l->size = l->size ? 2 * l->size : 64;
        l->v = realloc(l->v, l->size * sizeof(char *));
        if (l->v == NULL)
            fatal("realloc()", strerror(errno));
    }
    l->v[l->n++] = (char *)s;
    l->v[l->n] = NULL;
}

/* The libraries of clang's AROS driver, in its order */
static const char * const system_libraries[] =
{
    "-lcodesets", "-lkeymap", "-lexpansion", "-lcommodities", "-ldiskfont", "-lasl", "-lmuimaster", "-ldatatypes",
    "-lcybergraphics", "-lworkbench", "-licon", "-lintuition", "-lgadtools", "-llayers", "-laros", "-lpartition",
    "-liffparse", "-lgraphics", "-llocale", "-ldos", "-lutility", "-loop", "-lexec", "-lautoinit", "-llibinit", NULL
};

/* Compiler options a link has no use for */
static int is_ignored(const char *a)
{
    static const char * const exact[] =
        { "-no-pie", "-nopie", "-pipe", "-Qunused-arguments", "-posixc", "-stdlib=libc++", NULL };
    int i;

    for (i = 0; exact[i]; i++)
        if (strcmp(a, exact[i]) == 0)
            return 1;
    return a[1] == 'O' || a[1] == 'g' || a[1] == 'f' || a[1] == 'm' || a[1] == 'B' || a[1] == 'W' ||
           strncmp(a, "--target=", 9) == 0 || strncmp(a, "-std=", 5) == 0;
}

/* The names a version script lists before "local:"; no patterns */
static void read_exports(List *l, const char *file)
{
    FILE *f = fopen(file, "r");
    char word[4096];

    if (f == NULL)
        fatal(file, strerror(errno));
    while (fscanf(f, "%4095s", word) == 1 && strcmp(word, "local:") != 0)
    {
        size_t n = strlen(word);
        if (n < 2 || word[n - 1] != ';' || word[0] == '}')
            continue;
        word[n - 1] = '\0';
        if (strpbrk(word, "*?["))
            fatal(word, "patterns are not supported in a version script");
        /* the crate's metadata: read from the file, never loaded */
        if (strncmp(word, "rust_metadata_", 14) != 0)
            add(l, strdup(word));
    }
    fclose(f);
}

static int by_name(const void *a, const void *b)
{
    return strcmp(*(char *const *)a, *(char *const *)b);
}

/* Writes an object with the table of <aros/dlmodule.h>: __aros_dlmodule_exports, pairs of name and address sorted
 * by name, and __aros_dlmodule_export_count. */
static void write_exports(const char *file, List *l)
{
    enum { NONE, TEXT, DATA, RELA, SYMTAB, STRTAB, SHSTRTAB, SECTIONS };
    static const char shstr[] = "\0.rodata\0.data\0.rela.data\0.symtab\0.strtab\0.shstrtab";
    static const char own[] = "\0__aros_dlmodule_exports\0__aros_dlmodule_export_count";
    int n = l->n, i;
    size_t names = 8, at, slots = n ? n : 1;
    Ehdr eh = { { 0x7f, 'E', 'L', 'F', 2, 1, 1 } };
    Shdr sh[SECTIONS] = { { 0 } };
    Sym *sym = calloc(4 + n, sizeof(*sym));
    Rela *rela = calloc(2 * slots, sizeof(*rela));
    char *text, *str;
    FILE *f = fopen(file, "wb");

    if (f == NULL)
        fatal(file, strerror(errno));
    if (n > 1)
        qsort(l->v, n, sizeof(char *), by_name);
    for (i = 0; i < n; i++)
        names += strlen(l->v[i]) + 1;
    text = calloc(1, names);
    str = calloc(1, sizeof(own) + names);
    if (sym == NULL || rela == NULL || text == NULL || str == NULL)
        fatal("calloc()", strerror(errno));
    *(unsigned int *)text = n;
    memcpy(str, own, sizeof(own));

    sym[1].st_info = STB_LOCAL << 4 | STT_SECTION;
    sym[1].st_shndx = TEXT;
    sym[2].st_name = 1;
    sym[2].st_info = STB_GLOBAL << 4 | STT_OBJECT;
    sym[2].st_shndx = DATA;
    sym[2].st_size = 16 * slots;
    sym[3].st_name = 1 + sizeof("__aros_dlmodule_exports");
    sym[3].st_info = STB_GLOBAL << 4 | STT_OBJECT;
    sym[3].st_shndx = TEXT;
    sym[3].st_size = 4;
    for (i = 0, at = 8; i < n; i++)
    {
        strcpy(text + at, l->v[i]);
        strcpy(str + sizeof(own) + at - 8, l->v[i]);
        sym[4 + i].st_name = sizeof(own) + at - 8;
        sym[4 + i].st_info = STB_GLOBAL << 4;
        rela[2 * i].r_offset = 16 * i;
        rela[2 * i].r_info = (uint64_t)1 << 32 | R_AARCH64_ABS64;
        rela[2 * i].r_addend = at;
        rela[2 * i + 1].r_offset = 16 * i + 8;
        rela[2 * i + 1].r_info = (uint64_t)(4 + i) << 32 | R_AARCH64_ABS64;
        at += strlen(l->v[i]) + 1;
    }

    eh.e_type = ET_REL;
    eh.e_machine = EM_AARCH64;
    eh.e_version = 1;
    eh.e_ehsize = sizeof(eh);
    eh.e_shentsize = sizeof(sh[0]);
    eh.e_shnum = SECTIONS;
    eh.e_shstrndx = SHSTRTAB;
#define SECTION(s, name, type, flags, align, size) \
    (sh[s].sh_name = (name), sh[s].sh_type = (type), sh[s].sh_flags = (flags), sh[s].sh_addralign = (align), \
     sh[s].sh_size = (size))
    SECTION(TEXT, 1, SHT_PROGBITS, SHF_ALLOC, 8, names);
    SECTION(DATA, 9, SHT_PROGBITS, SHF_ALLOC | SHF_WRITE, 8, 16 * slots);
    SECTION(RELA, 15, SHT_RELA, SHF_INFO_LINK, 8, 2 * n * sizeof(*rela));
    SECTION(SYMTAB, 26, SHT_SYMTAB, 0, 8, (4 + n) * sizeof(*sym));
    SECTION(STRTAB, 34, SHT_STRTAB, 0, 1, sizeof(own) + names - 8);
    SECTION(SHSTRTAB, 42, SHT_STRTAB, 0, 1, sizeof(shstr));
#undef SECTION
    sh[RELA].sh_link = SYMTAB;
    sh[RELA].sh_info = DATA;
    sh[RELA].sh_entsize = sizeof(*rela);
    sh[SYMTAB].sh_link = STRTAB;
    sh[SYMTAB].sh_info = 2;                 /* the first global symbol */
    sh[SYMTAB].sh_entsize = sizeof(*sym);
    for (i = TEXT, at = sizeof(eh); i < SECTIONS; i++)
    {
        at = (at + 7) & ~(size_t)7;
        sh[i].sh_offset = at;
        at += sh[i].sh_size;
    }
    eh.e_shoff = (at + 7) & ~(size_t)7;
    fwrite(&eh, sizeof(eh), 1, f);
    for (i = TEXT; i < SECTIONS; i++)
    {
        static const char zero[8];
        char *table = calloc(16, slots);
        const void *data[] = { NULL, text, table, rela, sym, str, shstr };

        fwrite(zero, 1, sh[i].sh_offset - ftell(f), f);
        fwrite(data[i], 1, sh[i].sh_size, f);
        free(table);
    }
    while (ftell(f) < (long)eh.e_shoff)
        fputc(0, f);
    fwrite(sh, sizeof(sh), 1, f);
    if (ferror(f) | fclose(f))
        fatal(file, "cannot write");
    free(sym);
    free(rela);
    free(text);
    free(str);
}

/* An argument for the linker itself; collect-aros reads some of them */
static void add_linker(List *l, char *a)
{
    if (strcmp(a, "--strip-all") == 0 || strcmp(a, "-s") == 0 || strcmp(a, "--strip-debug") == 0 ||
        strcmp(a, "-S") == 0)
    {
        /* A program keeps its relocations and the symbols they name: both options drop the debug sections. */
        aros_link_strip_debug = 1;
        return;
    }
    add(l, a);
}

int main(int argc, char *argv[])
{
    List inputs = { 0 }, dirs = { 0 }, line = { 0 };
    List exports = { 0 };
    int startfiles = 1, libraries = 1, pthread = 0, fixed = 0, shared = 0, i;
    char *table = NULL;
    const char *output = "a.out";

    program_name = "aros-link";
    argv = expand_response_files(&argc, argv);

    for (i = 1; i < argc; i++)
    {
        char *a = argv[i], *next = i + 1 < argc ? argv[i + 1] : NULL;

        if (a[0] != '-' || a[1] == '\0')
        {
            size_t n = strlen(a);
            if (n > 2 && (!strcmp(a + n - 2, ".c") || !strcmp(a + n - 2, ".s") || !strcmp(a + n - 2, ".S")))
                fatal(a, "aros-link links objects, it does not compile");
            add(&inputs, a);
        }
        else if (strncmp(a, "-Wl,", 4) == 0)
        {
            char *part;
            for (part = strtok(a + 4, ","); part; part = strtok(NULL, ","))
            {
                if (strncmp(part, "--version-script=", 17) == 0)
                    read_exports(&exports, part + 17);
                else if (strcmp(part, "--no-undefined-version") != 0 && strncmp(part, "-soname=", 8) != 0)
                    add_linker(&inputs, part);
            }
        }
        else if (!strcmp(a, "-Xlinker") || !strcmp(a, "-o") || !strcmp(a, "-L") || !strcmp(a, "-l") ||
                 !strcmp(a, "-u") || !strcmp(a, "-z") || !strcmp(a, "-T") || !strcmp(a, "-e") ||
                 !strcmp(a, "-target") || !strcmp(a, "-arch"))
        {
            if (next == NULL)
                fatal(a, "argument missing");
            i++;
            if (a[1] == 'X')
                add_linker(&inputs, next);
            else if (a[1] == 'o')
                output = next;
            else if (a[1] == 'L' || a[1] == 'l')
            {
                char *s = xmalloc(strlen(next) + 3);
                sprintf(s, "%s%s", a, next);
                add(a[1] == 'L' ? &dirs : &inputs, s);
            }
            else if (a[2] == '\0')
            {
                add(&inputs, a);
                add(&inputs, next);
            }
        }
        else if (a[1] == 'o')
            output = a + 2;
        else if (a[1] == 'L')
            add(&dirs, a);
        else if (a[1] == 'l')
            add(&inputs, a);
        else if (!strcmp(a, "-s"))
            add_linker(&inputs, a);
        else if (!strcmp(a, "-r"))
            add(&inputs, a);
        else if (!strcmp(a, "-v") || !strcmp(a, "--verbose"))
            aros_link_verbose = 1;
        else if (!strcmp(a, "-nostdlib"))
            startfiles = libraries = 0;
        else if (!strcmp(a, "-nodefaultlibs"))
            libraries = 0;
        else if (!strcmp(a, "-nostartfiles"))
            startfiles = 0;
        else if (!strcmp(a, "-pthread") || !strcmp(a, "-pthreads"))
            pthread = 1;
        else if (!strcmp(a, "-shared"))
            shared = 1;
        else if (!strcmp(a, "-static"))
            fixed = 1;
        else if (!strcmp(a, "--version"))
        {
            puts("aros-link 1.0 (collect-aros for AROS AArch64)");
            return EXIT_SUCCESS;
        }
        else if (!is_ignored(a))
            fatal(a, "option not supported");
    }
    if (inputs.n == 0)
        fatal(NULL, "no input files");

    find_tools(argv[0]);
#ifdef __AROS__
    if (getenv("TMPDIR") == NULL)
        setenv("TMPDIR", "T:", 1);
#endif

    /* clang's order: start files, search directories, inputs, libraries */
    add(&line, "aros-link");
    add(&line, "--eh-frame-hdr");
    add(&line, "-o");
    add(&line, output);
    if (startfiles)
    {
        add(&line, join(sdk_path, shared ? "lib/dlmodule-startup.o" : "lib/startup.o"));
        add(&line, join(sdk_path, "lib/cxx-startup.o"));
    }
    for (i = 0; i < dirs.n; i++)
        add(&line, dirs.v[i]);
    {
        char *s = join(sdk_path, "lib"), *option = xmalloc(strlen(s) + 3);
        sprintf(option, "-L%s", s);
        add(&line, option);
        /* where collect-aros finds the files it adds itself */
        option = xmalloc(strlen(sdk_path) + sizeof("--sysroot="));
        sprintf(option, "--sysroot=%s", sdk_path);
        add(&line, option);
    }
    if (shared)
    {
        const char *dir = getenv("TMPDIR");
        char name[32];

        sprintf(name, "exports%lu.o", (unsigned long)getpid());
        table = join(dir ? dir : "/tmp", name);
        write_exports(table, &exports);
        add(&line, table);
    }
    for (i = 0; i < inputs.n; i++)
        add(&line, inputs.v[i]);

    if (libraries)
    {
        /* what the Rust SDK's aarch64-aros-cc adds; the archives give nothing to a C program */
        add(&line, "-laros_rs_platform");
        add(&line, "-lunwind");
        add(&line, "--start-group");
        if (pthread)
            add(&line, "-lpthread");
        add(&line, "-lmui");
        add(&line, "-larossupport");
        add(&line, "-lamiga");
        if (fixed)
            add(&line, "-lstdc.static");
        else
        {
            add(&line, "-lposixc");
            add(&line, "-lstdcio");
            add(&line, "-lstdc");
        }
        for (i = 0; system_libraries[i]; i++)
            add(&line, system_libraries[i]);
        add(&line, "-lclang_rt.builtins");
        add(&line, "--end-group");
    }

    if (aros_link_verbose)
    {
        for (i = 0; i < line.n; i++)
            fprintf(stderr, " \"%s\"", line.v[i]);
        fputc('\n', stderr);
    }
    i = collect_aros(line.n, line.v);
    if (table != NULL)
        remove(table);
    return i;
}
