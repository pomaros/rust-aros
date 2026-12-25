/* Copyright (c) 2026 John Knipper
 * SPDX-License-Identifier: MIT
 * ELF64, little endian: what aros-link reads and writes. */
#ifndef AROS_LINK_ELF64_H
#define AROS_LINK_ELF64_H
#include <stdint.h>

typedef struct
{
    unsigned char e_ident[16];
    uint16_t e_type, e_machine;
    uint32_t e_version;
    uint64_t e_entry, e_phoff, e_shoff;
    uint32_t e_flags;
    uint16_t e_ehsize, e_phentsize, e_phnum, e_shentsize, e_shnum, e_shstrndx;
} Ehdr;

typedef struct
{
    uint32_t sh_name, sh_type;
    uint64_t sh_flags, sh_addr, sh_offset, sh_size;
    uint32_t sh_link, sh_info;
    uint64_t sh_addralign, sh_entsize;
} Shdr;

typedef struct
{
    uint32_t st_name;
    unsigned char st_info, st_other;
    uint16_t st_shndx;
    uint64_t st_value, st_size;
} Sym;

typedef struct
{
    uint64_t r_offset, r_info;
    int64_t r_addend;
} Rela;

enum { ET_REL = 1, EM_AARCH64 = 183, SHT_PROGBITS = 1, SHT_SYMTAB = 2, SHT_STRTAB = 3, SHT_RELA = 4,
       SHF_WRITE = 1, SHF_ALLOC = 2, SHF_INFO_LINK = 0x40, R_AARCH64_ABS64 = 257,
       SHN_UNDEF = 0, SHN_ABS = 0xfff1, SHN_XINDEX = 0xffff,
       STB_LOCAL = 0, STB_GLOBAL = 1, STB_WEAK = 2, STT_OBJECT = 1, STT_SECTION = 3, STT_FILE = 4 };
#endif
