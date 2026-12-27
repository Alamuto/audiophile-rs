/* Os limites dos contadores de cobertura, que no Windows só vêm junto com o AddressSanitizer (os mesmos do
   sanitizer_coverage_win_sections.cpp do LLVM: o ligador ordena as seções pelo que vem depois do `$`). O fim dos
   contadores tem 1 byte: alinhado a 8, sobrariam contadores e a libFuzzer recusaria o programa. */
#include <stdint.h>
#pragma section(".SCOV$CA", read, write)
#pragma section(".SCOV$CZ", read, write)
#pragma section(".SCOVP$A", read)
#pragma section(".SCOVP$Z", read)
__declspec(allocate(".SCOV$CA")) uint64_t __start___sancov_cntrs = 0;
__declspec(allocate(".SCOV$CZ")) uint8_t __stop___sancov_cntrs = 0;
__declspec(allocate(".SCOVP$A")) const uint64_t __start___sancov_pcs = 0;
__declspec(allocate(".SCOVP$Z")) const uint64_t __stop___sancov_pcs = 0;
