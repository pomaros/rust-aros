/* Copyright (c) 2026 John Knipper
 * SPDX-License-Identifier: MIT
 * collect-aros's docommand.h for a system without fork() and without a native strip: posix_spawn(), and
 * --strip-debug given to every link instead of a strip run after them. */
#include <errno.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>
#include "aros-link.h"
#include "docommand.h"
#include "misc.h"

extern char **environ;

int aros_link_strip_debug, aros_link_verbose;

/* misc.h, in place of collect-aros's misc.c for its make_temp_file(): that one uses mkstemp(), which on AROS takes
 * its names from a rand() no program seeds and tests a name before it creates the file, so that two links running
 * at the same time wrote to the same files. The process id keeps them apart. */
char *program_name;

void nonfatal(const char *msg, const char *errorstr)
{
    if (msg != NULL)
        fprintf(stderr, "%s: %s: %s\n", program_name, msg, errorstr);
    else
        fprintf(stderr, "%s: %s\n", program_name, errorstr);
}

void fatal(const char *msg, const char *errorstr)
{
    nonfatal(msg, errorstr);
    exit(EXIT_FAILURE);
}

void *xmalloc(size_t size)
{
    void *p = malloc(size);

    if (p == NULL)
        fatal("malloc()", strerror(errno));
    return p;
}

char *make_temp_file(char *suffix)
{
    static unsigned count;
    const char *dir = getenv("TMPDIR");
    size_t n, size;
    char *name;
    FILE *f;

    (void)suffix;
    if (dir == NULL || *dir == '\0')
        dir = "/tmp";
    n = strlen(dir);
    size = n + 60;
    name = xmalloc(size);
    snprintf(name, size, "%s%saros-link.%lx.%u", dir, dir[n - 1] == ':' || dir[n - 1] == '/' ? "" : "/",
             (unsigned long)getpid(), count++);
    if ((f = fopen(name, "wb")) == NULL)
        return NULL;
    fclose(f);
    return name;
}

void docommandv(const char *command, char *argv[])
{
    char *args[64], *threads, option[40];
    pid_t pid;
    int n = 0, i, status, error;

    if (strcmp(command, "strip") == 0)
        return;
    for (i = 0; argv[i] != NULL; i++)
    {
        if (n >= 58)
            fatal(command, "too many arguments");
        args[n++] = argv[i];
    }
    if (aros_link_strip_debug)
        args[n++] = "--strip-debug";
    /* One thread is the fastest on the M1 for a small Rust program: 0.19 s, 0.36 s with eight. */
    threads = getenv("AROS_LINK_THREADS");
    snprintf(option, sizeof(option), "--threads=%s", threads && *threads ? threads : "1");
    args[n++] = option;
    args[n] = NULL;

    if (aros_link_verbose)
    {
        for (i = 0; i < n; i++)
            fprintf(stderr, " \"%s\"", args[i]);
        fputc('\n', stderr);
    }
    fflush(NULL);

    error = posix_spawn(&pid, command, NULL, NULL, args, environ);
    if (error != 0)
        fatal(command, strerror(error));
    while (waitpid(pid, &status, 0) == -1)
    {
        if (errno != EINTR)
            fatal(command, strerror(errno));
    }
    if (WIFSIGNALED(status))
    {
        char text[60];
        snprintf(text, sizeof(text), "ended by signal %d", WTERMSIG(status));
        fatal(command, text);
    }
    if (!WIFEXITED(status) || WEXITSTATUS(status) != 0)
        exit(EXIT_FAILURE);
}

void docommandvp(const char *command, char *argv[])
{
    docommandv(command, argv);
}
