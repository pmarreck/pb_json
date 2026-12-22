// No nonlocal jumps on Preview 1. All syntax, option and data errors are
// handled explicitly. An internal VM failure terminates only this instance.
#define LUAI_THROW(L,c) abort()
#define LUAI_TRY(L,c,a) a
#define luai_jmpbuf int
