/* Copyright (c) 2026 John Knipper
 * SPDX-License-Identifier: MIT
 * What collect-aros.c takes from its env.h, for the copy inside aros-link. */
#ifndef AROS_LINK_ENV_H
#define AROS_LINK_ENV_H
extern char *aros_link_ld(void);
#define LD_NAME       aros_link_ld()
#define STRIP_NAME    "strip"     /* docommand.c answers it: the links already left the debug sections out */
#define OBJECT_FORMAT "-maarch64elf"
#endif
