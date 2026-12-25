/*
    Copyright (C) 2026 John KNIPPER <code@jkn.me>.
    SPDX-License-Identifier: MIT

    File names of a Rust program. Rust text is UTF-8 and DOS names are
    ISO-8859-1; posixc converts between them in a program that says so.
    A C library without the call leaves the names as they are.
*/
#include <unistd.h>

void aros_rs_names_utf8(void);

void aros_rs_names_utf8(void)
{
#ifdef __POSIXC_NAMES_UTF8
    __posixc_names_utf8();
#else
#warning "this SDK has no __posixc_names_utf8(): accented file names stay in ISO-8859-1"
#endif
}
