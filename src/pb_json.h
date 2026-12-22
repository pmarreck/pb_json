#ifndef PB_JSON_H
#define PB_JSON_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif

enum pb_json_op {
    PB_ENCODE = 0, PB_DECODE = 1, PB_VALIDATE = 2, PB_INSPECT = 3,
    PB_EXTRACT = 4, PB_ENCODE_LITERAL = 5,
    PB_VALUE_ENCODE = 6, PB_VALUE_DECODE = 7, PB_VALUE_EXTRACT = 8,
    PB_VALUE_ENCODE_LITERAL = 9, PB_EXTRACT_TAGGED = 10
};

typedef struct {
    char *data;
    size_t len, offset, line, column;
} pb_json_result;

/* One document or decoded value per call. No global state. Inputs are
 * borrowed until return and may be NULL only at length zero. PB_EXTRACT
 * and PB_EXTRACT_TAGGED take a JSON Pointer. An empty pointer selects the
 * root. PB_EXTRACT and PB_VALUE_EXTRACT also accept decoded ASCII text.
 *
 * Pass a writable, unowned result. Status 0 means success, 1 invalid input,
 * 2 bad arguments, 3 allocation failure. Data is length-delimited and can be
 * NULL when empty. On error it holds a diagnostic if available. Offsets are
 * zero-based bytes, lines and Unicode scalar columns start at one.
 * Call pb_json_release after either success or failure. */
int pb_json_process(int op, const char *input, size_t len,
                    const char *pointer, size_t pointer_len, pb_json_result *out);
/* As above. If provided, tagged is set to 1 for a successful tagged
 * extraction and 0 otherwise. No change to the pb_json_result layout. */
int pb_json_process_info(int op, const char *input, size_t len,
                         const char *pointer, size_t pointer_len, pb_json_result *out,
                         int *tagged);
void pb_json_release(pb_json_result *out);

/* Optional host storage for inputs and result structures. Pair only these
 * allocations with pb_json_free. Do not free result.data separately. */
void *pb_json_alloc(size_t len);
void pb_json_free(void *ptr);

#ifdef __cplusplus
}
#endif
#endif
