/* Lets a program built on a recent Linux start on an older one (glibc 2.35, Ubuntu 22.04).
 *
 * glibc 2.38 and 2.43 gave these functions new versions, and a program linked there asks for them. The link step sends
 * each call here (ld's --wrap, see build-appimage.sh), and here it goes to the version every glibc has. */
#define OLD(name) __asm__(".symver old_" #name "," #name "@GLIBC_2.2.5")
#define ONE(name) float old_##name(float); OLD(name); float __wrap_##name(float x) { return old_##name(x); }
#define TWO(name) float old_##name(float, float); OLD(name); float __wrap_##name(float x, float y) { return old_##name(x, y); }
ONE(acosf) ONE(asinf) ONE(log10f) ONE(sinhf) ONE(coshf) ONE(acoshf) ONE(atanhf)
TWO(atan2f) TWO(remainderf)

#define STR(type, name) type old_##name(const char *, char **, int); OLD(name); \
  type __wrap___isoc23_##name(const char *s, char **end, int base) { return old_##name(s, end, base); }
STR(long, strtol) STR(unsigned long, strtoul) STR(long long, strtoll) STR(unsigned long long, strtoull)
