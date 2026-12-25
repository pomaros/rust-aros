# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# ld.lld for AROS: lld's ELF linker without LTO, so that no LLVM code generator is linked in.
# Built inside the LLVM tree as an external project; LLD_SRC names the lld source tree.
set(LLVM_TARGET_DEFINITIONS ${LLD_SRC}/ELF/Options.td)
tablegen(LLVM Options.inc -gen-opt-parser-defs)
add_public_tablegen_target(ArosElfOptions)

file(WRITE ${CMAKE_CURRENT_BINARY_DIR}/VCSVersion.inc "#undef LLD_REVISION\n#undef LLD_REPOSITORY\n")
file(MAKE_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/include/lld/Common)
set(LLD_VERSION ${LLVM_VERSION_MAJOR}.${LLVM_VERSION_MINOR}.${LLVM_VERSION_PATCH})
configure_file(${LLD_SRC}/include/lld/Common/Version.inc.in ${CMAKE_CURRENT_BINARY_DIR}/include/lld/Common/Version.inc)

file(GLOB ELF_SOURCES ${LLD_SRC}/ELF/*.cpp ${LLD_SRC}/ELF/Arch/*.cpp)
list(REMOVE_ITEM ELF_SOURCES ${LLD_SRC}/ELF/LTO.cpp)
file(GLOB COMMON_SOURCES ${LLD_SRC}/Common/*.cpp)
list(REMOVE_ITEM COMMON_SOURCES ${LLD_SRC}/Common/TargetOptionsCommandFlags.cpp)

# --call-graph-profile-sort needs this one file of LLVMTransformUtils
set(LAYOUT_SOURCE ${LLVM_MAIN_SRC_DIR}/lib/Transforms/Utils/CodeLayout.cpp)

set(LLVM_LINK_COMPONENTS BinaryFormat Core DebugInfoDWARF Demangle MC Object Option Support TargetParser)
add_llvm_executable(ld.lld main.cpp no-lto.cpp ${ELF_SOURCES} ${COMMON_SOURCES} ${LAYOUT_SOURCE} PARTIAL_SOURCES_INTENDED
                    DEPENDS ArosElfOptions intrinsics_gen)
target_include_directories(ld.lld BEFORE PRIVATE ${CMAKE_CURRENT_BINARY_DIR}/include ${CMAKE_CURRENT_BINARY_DIR}
                           ${LLD_SRC}/include ${LLD_SRC}/ELF)
target_compile_definitions(ld.lld PRIVATE LLD_NO_LTO)

# aarch64-aros-as: the assembler rustc's Cranelift backend starts for inline assembly.
set(LLVM_LINK_COMPONENTS AArch64AsmParser AArch64Desc AArch64Info MC MCParser Support TargetParser)
add_llvm_executable(aarch64-aros-as as.cpp PARTIAL_SOURCES_INTENDED)
