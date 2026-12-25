/* Copyright (c) 2026 John Knipper
 * SPDX-License-Identifier: MIT
 * collect-aros's backend.h for ELF64 little endian, reading the object itself. backend-generic.c runs nm and
 * objdump through popen() and reads their text; neither program exists on AROS. The answers are the same. */
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "backend.h"
#include "misc.h"
#include "elf64.h"

typedef struct
{
    char *name;
    int undefined, weak, absolute;
} Symbol;

typedef struct
{
    char **sections;
    char *sectionnames, *names;
    Symbol *symbols;            /* the global and weak ones, by name */
    size_t nsections, nsymbols;
} Object;

static void *read_at(FILE *f, const char *file, uint64_t offset, uint64_t size)
{
    char *data;

    if (size > SIZE_MAX - 1 || offset > INT64_MAX)
        fatal(file, "damaged ELF file");
    data = xmalloc(size + 1);
    if (fseeko(f, (off_t)offset, SEEK_SET) != 0 || fread(data, 1, size, f) != size)
        fatal(file, "cannot read the ELF tables");
    data[size] = '\0';
    return data;
}

static int by_name(const void *a, const void *b)
{
    return strcmp(((const Symbol *)a)->name, ((const Symbol *)b)->name);
}

static Object *load(const char *file)
{
    Object *o = xmalloc(sizeof(*o));
    FILE *f = fopen(file, "rb");
    Ehdr *h;
    Shdr *s, *sym = NULL;
    uint64_t n, strndx, i;

    memset(o, 0, sizeof(*o));
    if (f == NULL)
        fatal(file, strerror(errno));
    h = read_at(f, file, 0, sizeof(*h));
    if (memcmp(h->e_ident, "\177ELF\2\1", 6) != 0 || h->e_shentsize != sizeof(Shdr) || h->e_shoff == 0)
        fatal(file, "not a 64-bit little endian ELF file");
    n = h->e_shnum;
    strndx = h->e_shstrndx;
    if (n == 0 || strndx == SHN_XINDEX)
    {
        /* more than 65279 sections: the counts are in section 0 */
        s = read_at(f, file, h->e_shoff, sizeof(*s));
        if (n == 0)
            n = s->sh_size;
        if (strndx == SHN_XINDEX)
            strndx = s->sh_link;
        free(s);
    }
    if (n > UINT32_MAX || strndx >= n)
        fatal(file, "damaged ELF file");
    s = read_at(f, file, h->e_shoff, n * sizeof(*s));
    o->sectionnames = read_at(f, file, s[strndx].sh_offset, s[strndx].sh_size);
    o->sections = xmalloc(n * sizeof(char *));
    o->nsections = n;
    for (i = 0; i < n; i++)
    {
        o->sections[i] = s[i].sh_name < s[strndx].sh_size ? o->sectionnames + s[i].sh_name : "";
        if (s[i].sh_type == SHT_SYMTAB)
            sym = &s[i];
    }
    if (sym != NULL)
    {
        Sym *table = read_at(f, file, sym->sh_offset, sym->sh_size);
        uint64_t count = sym->sh_size / sizeof(Sym);
        Shdr *str;

        if (sym->sh_link >= n)
            fatal(file, "damaged ELF file");
        str = &s[sym->sh_link];
        o->names = read_at(f, file, str->sh_offset, str->sh_size);
        o->symbols = xmalloc((count + 1) * sizeof(Symbol));
        for (i = 1; i < count; i++)
        {
            Sym *y = &table[i];
            Symbol *out = &o->symbols[o->nsymbols];
            int bind = y->st_info >> 4, type = y->st_info & 15;

            if (bind == STB_LOCAL || type == STT_SECTION || type == STT_FILE || y->st_name >= str->sh_size)
                continue;
            out->name = o->names + y->st_name;
            out->undefined = y->st_shndx == SHN_UNDEF;
            out->absolute = y->st_shndx == SHN_ABS;
            out->weak = bind == STB_WEAK;
            o->nsymbols++;
        }
        qsort(o->symbols, o->nsymbols, sizeof(Symbol), by_name);
        free(table);
    }
    free(s);
    free(h);
    fclose(f);
    return o;
}

static void release(Object *o)
{
    free(o->sections);
    free(o->sectionnames);
    free(o->names);
    free(o->symbols);
    free(o);
}

static void prepend(setnode **list, const char *name, int offset, unsigned long pri)
{
    setnode *node = xmalloc(sizeof(*node));

    node->secname = strdup(name);
    if (node->secname == NULL)
        fatal("strdup()", strerror(errno));
    node->off_setname = offset;
    node->pri = pri;
    node->next = *list;
    *list = node;
}

void backend_init(char *ldname)
{
    (void)ldname;
}

void collect_sets(const char *file, setnode **setlist)
{
    Object *o = load(file);
    size_t i;

    parse_format("elf64");
    for (i = 0; i < o->nsections; i++)
    {
        /* parse_secname() cuts the name at its priority */
        char *name = strdup(o->sections[i]);
        if (name == NULL)
            fatal("strdup()", strerror(errno));
        if (strlen(name) > 200)
            name[200] = '\0';
        parse_secname(name, setlist);
        free(name);
    }
    release(o);
}

void collect_libs(const char *file, setnode **liblist)
{
    Object *o = load(file);
    size_t i;

    for (i = 0; i < o->nsymbols; i++)
    {
        Symbol *s = &o->symbols[i];
        char *dot, *end;
        long pri;

        if (strncmp(s->name, "__aros_libreq_", 14) != 0)
            continue;
        if (s->undefined)
        {
            if (s->weak)
                prepend(liblist, s->name, 14, 0);
            continue;
        }
        /* AROS_LIBREQ() writes "name.version", weak and absolute */
        if ((!s->weak && !s->absolute) || (dot = strchr(s->name + 14, '.')) == NULL)
            continue;
        pri = strtoul(dot + 1, &end, 0);
        if (end == dot + 1)
            continue;
        *dot = '\0';
        prepend(liblist, s->name, 14, pri);
        *dot = '.';
    }
    release(o);
}

void collect_extra(const char *file, setnode **liblist)
{
    Object *o = load(file);
    int pthread_added = 0;
    size_t i;

    for (i = 0; i < o->nsymbols; i++)
    {
        Symbol *s = &o->symbols[i];
        char *path;

        if (!s->undefined)
            continue;
        if (s->weak && strncmp(s->name, "__cxa_pure_virtual", 18) == 0)
            path = objlib_path(AROSOBJ_CXXPUREVIRT);
        else if (!s->weak && !pthread_added && strncmp(s->name, "pthread_", 8) == 0)
        {
            path = objlib_path(AROSLIB_PTHREAD);
            pthread_added = 1;
        }
        else
            continue;
        prepend(liblist, path, 0, 0);
        free(path);
    }
    release(o);
}

int check_and_print_undefined_symbols(const char *file)
{
    Object *o = load(file);
    int found = 0;
    size_t i;

    for (i = 0; i < o->nsymbols; i++)
    {
        if (!o->symbols[i].undefined || o->symbols[i].weak)
            continue;
        if (!found++)
            fprintf(stderr, "There are undefined symbols in '%s':\n", file);
        fprintf(stderr, "                 U %s\n", o->symbols[i].name);
    }
    release(o);
    return found != 0;
}

int has_undefined_symbols(const char *file)
{
    Object *o = load(file);
    int found = 0;
    size_t i;

    for (i = 0; i < o->nsymbols && !found; i++)
        found = o->symbols[i].undefined;
    release(o);
    return found;
}

int has_library_references(const char *file)
{
    Object *o = load(file);
    int found = 0;
    size_t i;

    for (i = 0; i < o->nsymbols && !found; i++)
        found = o->symbols[i].undefined && !o->symbols[i].weak && !ldscript_defines(o->symbols[i].name);
    release(o);
    return found;
}
