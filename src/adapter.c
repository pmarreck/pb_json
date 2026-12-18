#include <yyjson.h>
#include "adapter.h"

pj_doc *pj_parse(const char *input, size_t len, size_t *pos, size_t *count, const char **why) {
    yyjson_read_err error = {0};
    // Without READ_INSITU yyjson copies the input and leaves the caller's
    // buffer untouched. Never evaluate numbers, including extreme exponents.
    pj_doc *doc = yyjson_read_opts((char *)input, len, YYJSON_READ_NUMBER_AS_RAW,
                                   NULL, &error);
    if (!doc) {
        *pos = error.pos;
        *why = len ? error.msg : "empty input";
    }
    else *count = yyjson_doc_get_val_count(doc);
    return doc;
}

void pj_close(pj_doc *doc) {
    yyjson_doc_free(doc);
}

void pj_get(pj_doc *doc, size_t index, pj_token *result) {
    // Immutable yyjson 0.13 stores the entire tree in preorder, including
    // object names. Keep this layout dependency on the C side of the ABI.
    *result = (pj_token){0};
    if (index >= yyjson_doc_get_val_count(doc)) return;
    yyjson_val *v = yyjson_doc_get_root(doc) + index;
    if (yyjson_is_obj(v)) result->kind = PJ_OBJECT;
    else if (yyjson_is_arr(v)) result->kind = PJ_ARRAY;
    else if (yyjson_is_str(v)) {
        result->kind = PJ_STRING;
        result->data = yyjson_get_str(v);
    }
    result->size = yyjson_get_len(v);
}

const char *pj_lookup(pj_doc *doc, const char *pointer, size_t len, size_t *size) {
    yyjson_val *v = yyjson_doc_ptr_getn(doc, pointer, len);
    if (!yyjson_is_str(v)) return NULL;
    *size = yyjson_get_len(v);
    return yyjson_get_str(v);
}

char *pj_quote(const char *str, size_t len, size_t *size) {
    yyjson_val v = {0};
    if (!yyjson_set_strn(&v, str, len)) return NULL;
    return yyjson_val_write(&v, 0, size);
}

void pj_release(char *quoted) {
    free(quoted);
}
