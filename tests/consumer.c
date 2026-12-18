#include <yyjson.h>
#include <string.h>

int check_numbers(void) {
    const char numbers[] = "[9007199254740993,-0,1.2300,1e+9999]";
    yyjson_doc *doc = yyjson_read(numbers, sizeof numbers - 1, YYJSON_READ_NUMBER_AS_RAW);
    if (!doc) return 2;
    size_t len;
    char *out = yyjson_write(doc, 0, &len);
    int failed = !out || len != sizeof numbers - 1 || memcmp(out, numbers, len);
    free(out);
    yyjson_doc_free(doc);
    return failed;
}
