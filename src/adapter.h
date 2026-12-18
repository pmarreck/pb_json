#include <stddef.h>
// Private LuaJIT ABI. All buffers are pointer + byte count.
// Callers provide non-null input and out pointers. No shared mutable state.
// The document owns token data until pj_close. pj_quote returns an independent
// allocation. NULL indicates failure for parse, lookup or quotation.
typedef struct yyjson_doc pj_doc;
typedef enum { PJ_OTHER, PJ_OBJECT, PJ_ARRAY, PJ_STRING } pj_kind;
typedef struct { pj_kind kind; size_t size; const char *data; } pj_token;

pj_doc *pj_parse(const char *input, size_t len, size_t *pos, size_t *count, const char **why);
void pj_close(pj_doc *doc);
void pj_get(pj_doc *doc, size_t index, pj_token *result);
const char *pj_lookup(pj_doc *doc, const char *pointer, size_t len, size_t *size);
char *pj_quote(const char *str, size_t len, size_t *size);
void pj_release(char *quoted);
