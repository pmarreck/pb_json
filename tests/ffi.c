#include <pb_json.h>
#include <assert.h>
#include <string.h>

static void check(int op, const char *s, size_t n, const char *want, size_t m) {
    pb_json_result result;
    assert(pb_json_process(op, s, n, NULL, 0, &result) == 0);
    assert(result.len == m && (!m || !memcmp(result.data, want, m)));
    pb_json_release(&result);
    assert(!result.data && !result.len);
}

int main(void) {
    char *s = pb_json_alloc(3);
    assert(s);
    memcpy(s, "a\0b", 3);
    check(PB_VALUE_ENCODE, s, 3, "a·b", 4);
    check(PB_VALUE_DECODE, "a·b", 4, s, 3);
    pb_json_free(s);
    check(PB_VALUE_ENCODE, NULL, 0, NULL, 0);
    check(PB_VALIDATE, "true", 4, NULL, 0);
    check(PB_DECODE, "\"¶\"", 4, "\"\\n\"", 4);
    check(PB_ENCODE, "\"\\n\"", 4, "\"¶\"", 4);
    const char json[] = "{\"blob\":\"\\uf000ρΒ1_·Ż\"}";
    pb_json_result result;
    assert(!pb_json_process(PB_EXTRACT, json, sizeof json - 1, "/blob", 5, &result));
    assert(result.len == 2 && !memcmp(result.data, "\0\377", 2));
    pb_json_release(&result);
    int tagged = -1;
    assert(!pb_json_process_info(PB_EXTRACT, json, sizeof json - 1, "/blob", 5, &result, &tagged));
    assert(tagged == 1);
    pb_json_release(&result);
    const char path[] = "{\"path\":\"⧷⧷srv⧷logs⧷a\"}";
    const char expected[] = "\\\\srv\\logs\\a";
    assert(!pb_json_process_info(PB_EXTRACT, path, sizeof path - 1, "/path", 5, &result, &tagged));
    assert(tagged == 0 && result.len == sizeof expected - 1 && !memcmp(result.data, expected, result.len));
    pb_json_release(&result);
    assert(pb_json_process(PB_EXTRACT_TAGGED, path, sizeof path - 1, "/path", 5, &result) == 1);
    assert(result.offset == 8 && result.line == 1 && result.column == 9);
    pb_json_release(&result);
    check(PB_VALUE_EXTRACT, "A·B", 4, "A\0B", 3);
    const char invalid[] = "{\n  \"é\": \"\\ud83d\\ude80\\n\"}";
    assert(pb_json_process(PB_VALIDATE, invalid, sizeof invalid - 1, NULL, 0, &result) == 1);
    assert(result.line == 2 && result.column == 21 && result.offset == 23);
    pb_json_release(&result);
    assert(pb_json_process(PB_VALIDATE, NULL, 1, NULL, 0, &result) == 2);
    assert(pb_json_process(-1, NULL, 0, NULL, 0, &result) == 2);
    assert(pb_json_process(0, NULL, 0, NULL, 0, NULL) == 2);
}
