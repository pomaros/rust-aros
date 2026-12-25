// Copyright (c) 2026 John Knipper
// SPDX-License-Identifier: MIT
// The start of ld.lld on AROS: only the ELF linker, whatever name the program was started under.
#include "lld/Common/Driver.h"
#include "llvm/ADT/ArrayRef.h"
#include "llvm/ADT/SmallVector.h"
#include "llvm/Support/raw_ostream.h"
#ifdef __AROS__
#include <cstdlib>
#include <pthread.h>
#endif

LLD_HAS_DRIVER(elf)

#ifdef __AROS__
// startup.o gives the program this much stack; a Shell's default is 40 KB.
extern "C" {
extern unsigned int __stack;
unsigned int __stack = 16 * 1024 * 1024;
}

// Destructors of thread_local objects. libc++abi's version calls the C library's __cxa_thread_atexit_impl
// when there is one, through a weak reference that would stay undefined in this program. This one is its
// other half: a list for each thread, run by the destructor of a pthread key.
namespace {
struct ThreadDtor {
  void (*run)(void *);
  void *object;
  ThreadDtor *next;
};
pthread_key_t dtorKey;
pthread_once_t dtorOnce = PTHREAD_ONCE_INIT;

void runDtors(void *list) {
  // A destructor can register another one: that makes the key non-null again, and pthread calls us again.
  for (auto *d = static_cast<ThreadDtor *>(list); d;) {
    ThreadDtor *next = d->next;
    d->run(d->object);
    std::free(d);
    d = next;
  }
}
void makeKey() {
  if (pthread_key_create(&dtorKey, runDtors) != 0)
    std::abort();
}
} // namespace

extern "C" int __cxa_thread_atexit(void (*run)(void *), void *object, void *) {
  pthread_once(&dtorOnce, makeKey);
  auto *d = static_cast<ThreadDtor *>(std::malloc(sizeof(ThreadDtor)));
  if (!d)
    return -1;
  *d = {run, object, static_cast<ThreadDtor *>(pthread_getspecific(dtorKey))};
  return pthread_setspecific(dtorKey, d) == 0 ? 0 : -1;
}
#endif

namespace lld {
int unsafeLldMain(llvm::ArrayRef<const char *> args, llvm::raw_ostream &stdoutOS,
                  llvm::raw_ostream &stderrOS, llvm::ArrayRef<DriverDef> drivers, bool exitEarly);
}

int main(int argc, char **argv) {
  llvm::SmallVector<const char *, 64> args(argv, argv + argc);
  if (args.empty())
    args.push_back("ld.lld");
  args[0] = "ld.lld";
  return lld::unsafeLldMain(args, llvm::outs(), llvm::errs(), {{lld::Gnu, &lld::elf::link}},
                            /*exitEarly=*/true);
}
