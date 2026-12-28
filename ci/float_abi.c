#include <float.h>

#if defined(_M_IX86)
_Static_assert(sizeof(void *) == 4, "32-bit Windows");
#else
_Static_assert(sizeof(void *) == 8, "64-bit pointer");
#endif

// Float has its integer storage's ABI. A C long double need not even have an x87 payload.
_Static_assert(sizeof(float) == 4 && FLT_MANT_DIG == 24, "binary32");
_Static_assert(sizeof(double) == 8 && DBL_MANT_DIG == 53, "binary64");
#if defined(__APPLE__) && defined(__x86_64__)
_Static_assert(sizeof(long double) == 16 && LDBL_MANT_DIG == 64, "padded x87");
#elif defined(_MSC_VER) || (defined(__APPLE__) && defined(__aarch64__))
_Static_assert(sizeof(long double) == 8 && LDBL_MANT_DIG == 53, "binary64 long double");
#else
#error "Check the long double layout on this target"
#endif
