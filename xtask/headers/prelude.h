// Included ahead of each C++ file when `cargo xtask class` asks Clang for Windows class layouts.
// The headers underneath are Linux ones, where `long` is 8 bytes; for the Windows target it is 4.
// So the fixed-width types are defined here, and glibc's own definitions are switched off.
#pragma once
#define _STDINT_H 1
#define _BITS_STDINT_INTN_H 1
#define _BITS_STDINT_UINTN_H 1
#define _BITS_FLOATN_H
#define __time_t_defined 1

typedef signed char int8_t;
typedef short int16_t;
typedef int int32_t;
typedef long long int64_t;
typedef unsigned char uint8_t;
typedef unsigned short uint16_t;
typedef unsigned int uint32_t;
typedef unsigned long long uint64_t;

typedef int8_t int_least8_t, int_fast8_t;
typedef int16_t int_least16_t;
typedef int32_t int_least32_t, int_fast16_t, int_fast32_t;
typedef int64_t int_least64_t, int_fast64_t, intmax_t, intptr_t, time_t;
typedef uint8_t uint_least8_t, uint_fast8_t;
typedef uint16_t uint_least16_t, char16_t;
typedef uint32_t uint_least32_t, uint_fast16_t, uint_fast32_t, char32_t;
typedef uint64_t uint_least64_t, uint_fast64_t, uintmax_t, uintptr_t;

extern "C" void *_aligned_malloc(unsigned long long, unsigned long long);
extern "C" void _aligned_free(void *);
