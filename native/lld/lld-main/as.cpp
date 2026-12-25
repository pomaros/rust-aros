// Copyright (c) 2026 John Knipper
// SPDX-License-Identifier: MIT
// The assembler of the Rust installation on AROS: rustc's Cranelift backend hands it the inline assembly
// of a crate. LLVM's integrated assembler for AArch64 with every CPU feature allowed.
//   aarch64-aros-as -o OUTPUT [INPUT]      INPUT: standard input when absent or "-"
#include "llvm/MC/MCAsmBackend.h"
#include "llvm/MC/MCAsmInfo.h"
#include "llvm/MC/MCCodeEmitter.h"
#include "llvm/MC/MCContext.h"
#include "llvm/MC/MCInstrInfo.h"
#include "llvm/MC/MCObjectFileInfo.h"
#include "llvm/MC/MCObjectWriter.h"
#include "llvm/MC/MCParser/MCAsmParser.h"
#include "llvm/MC/MCParser/MCTargetAsmParser.h"
#include "llvm/MC/MCRegisterInfo.h"
#include "llvm/MC/MCStreamer.h"
#include "llvm/MC/MCSubtargetInfo.h"
#include "llvm/MC/MCTargetOptions.h"
#include "llvm/MC/TargetRegistry.h"
#include "llvm/Support/MemoryBuffer.h"
#include "llvm/Support/SourceMgr.h"
#include "llvm/Support/raw_ostream.h"
#include <cstring>
#include <memory>

using namespace llvm;

#ifdef __AROS__
extern "C" {
extern unsigned int __stack;
unsigned int __stack = 4 * 1024 * 1024;
}
#endif

extern "C" {
void LLVMInitializeAArch64TargetInfo();
void LLVMInitializeAArch64TargetMC();
void LLVMInitializeAArch64AsmParser();
}

static int fail(const Twine &message) {
  errs() << "aarch64-aros-as: " << message << "\n";
  return 1;
}

int main(int argc, char **argv) {
  const char *input = "-", *output = nullptr;
  for (int i = 1; i < argc; i++) {
    if (!std::strcmp(argv[i], "-o") && i + 1 < argc)
      output = argv[++i];
    else if (argv[i][0] != '-' || !argv[i][1])
      input = argv[i];
    else
      return fail(Twine("unknown option ") + argv[i]);
  }
  if (!output)
    return fail("no output file: -o FILE [INPUT]");

  LLVMInitializeAArch64TargetInfo();
  LLVMInitializeAArch64TargetMC();
  LLVMInitializeAArch64AsmParser();

  const char *name = "aarch64-unknown-none-elf";
  Triple triple(name);
  std::string error;
  const Target *target = TargetRegistry::lookupTarget(name, error);
  if (!target)
    return fail(error);

  auto buffer = MemoryBuffer::getFileOrSTDIN(input);
  if (!buffer)
    return fail(Twine(input) + ": " + buffer.getError().message());
  SourceMgr sources;
  sources.AddNewSourceBuffer(std::move(*buffer), SMLoc());

  MCTargetOptions options;
  std::unique_ptr<MCRegisterInfo> registers(target->createMCRegInfo(name));
  std::unique_ptr<MCAsmInfo> info(target->createMCAsmInfo(*registers, name, options));
  std::unique_ptr<MCSubtargetInfo> subtarget(target->createMCSubtargetInfo(name, "generic", "+all"));
  std::unique_ptr<MCInstrInfo> instructions(target->createMCInstrInfo());
  MCContext context(triple, info.get(), registers.get(), subtarget.get(), &sources, &options);
  std::unique_ptr<MCObjectFileInfo> file(target->createMCObjectFileInfo(context, /*PIC=*/false, /*LargeCodeModel=*/true));
  context.setObjectFileInfo(file.get());

  SmallVector<char, 0> object;
  raw_svector_ostream stream(object);
  std::unique_ptr<MCAsmBackend> backend(target->createMCAsmBackend(*subtarget, *registers, options));
  std::unique_ptr<MCObjectWriter> writer = backend->createObjectWriter(stream);
  std::unique_ptr<MCCodeEmitter> emitter(target->createMCCodeEmitter(*instructions, context));
  std::unique_ptr<MCStreamer> streamer(target->createMCObjectStreamer(
      triple, context, std::move(backend), std::move(writer), std::move(emitter), *subtarget));

  std::unique_ptr<MCAsmParser> parser(createMCAsmParser(sources, context, *streamer, *info));
  std::unique_ptr<MCTargetAsmParser> targetParser(
      target->createMCAsmParser(*subtarget, *parser, *instructions, options));
  if (!targetParser)
    return fail("no AArch64 assembly parser");
  parser->setTargetParser(*targetParser);
  if (parser->Run(/*NoInitialTextSection=*/false) || context.hadError())
    return 1; // the errors are printed

  std::error_code code;
  raw_fd_ostream out(output, code);
  if (code)
    return fail(Twine(output) + ": " + code.message());
  out.write(object.data(), object.size());
  out.close();
  return out.has_error() ? fail(Twine(output) + ": " + out.error().message()) : 0;
}
