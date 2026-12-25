// Copyright (c) 2026 John Knipper
// SPDX-License-Identifier: MIT
// Stands in for lld/ELF/LTO.cpp and the parts of LLVMLTO that the ELF linker refers to. An LLVM bitcode
// input is refused with an error; everything else in lld is unchanged.
#include "InputFiles.h"
#include "LTO.h"
#include "llvm/CodeGen/CommandFlags.h"
#include "llvm/LTO/LTO.h"
#include "llvm/Support/Error.h"
#include "llvm/Support/ErrorHandling.h"

using namespace llvm;

static const char noLto[] = "LLVM bitcode input: this ld.lld is built without LTO";

Expected<std::unique_ptr<lto::InputFile>> lto::InputFile::create(MemoryBufferRef) {
  return createStringError(inconvertibleErrorCode(), noLto);
}

lto::InputFile::~InputFile() = default;

// Common/CommonLinkerContext.cpp registers the code generator's options for LTO.
codegen::RegisterCodeGenFlags::RegisterCodeGenFlags() {}

SmallVector<const char *> lto::LTO::getRuntimeLibcallSymbols(const Triple &) { return {}; }

namespace lld::elf {
BitcodeCompiler::BitcodeCompiler(Ctx &ctx) : ctx(ctx) { (void)this->ctx; }
BitcodeCompiler::~BitcodeCompiler() = default;
void BitcodeCompiler::add(BitcodeFile &) { report_fatal_error(noLto); }
SmallVector<std::unique_ptr<InputFile>, 0> BitcodeCompiler::compile() { return {}; }
} // namespace lld::elf
