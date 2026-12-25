/* Copyright (c) 2026 John Knipper
 * SPDX-License-Identifier: MIT */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char *argv[])
{
    char *s = strdup("Hello from C linked on AROS");
    printf("%s, %d argument(s), %.3f\n", s, argc - 1, argc * 1.5);
    free(s);
    return argc > 3 ? 3 : 0;
}
