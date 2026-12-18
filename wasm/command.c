// WASI Preview 1 frontend. The only codec dependency is the public C ABI.
#include <pb_json.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static const char usage[] =
    "Usage: pb-json encode|decode|validate|inspect|extract [OPTIONS] [FILE|-]\n"
    "  --literal-tags     Encode all strings as literal text\n"
    "  --pointer PATH     Extract by JSON Pointer (default root)\n"
    "  --lines            One JSON value per line (.jsonl or .ndjson)\n"
    "  --document         Process one document (default on stdin)\n"
    "  --help, --about    Show usage or build details\n";

static bool ends(const char *path, const char *suffix) {
    size_t n = strlen(path), m = strlen(suffix);
    return n >= m && !memcmp(path + n - m, suffix, m);
}

static int process(int op, const char *data, size_t len, const char *pointer,
                   uint64_t record, uint64_t base) {
    pb_json_result result;
    int status = pb_json_process(op, data, len, pointer, pointer ? strlen(pointer) : 0, &result);
    if (status) {
        fputs("pb-json: ", stderr);
        if (record) fprintf(stderr, "record %llu: ", (unsigned long long)record);
        if (result.len) fwrite(result.data, 1, result.len, stderr);
        else fputs("processing failed", stderr);
        if (record) fprintf(stderr, " (stream byte %llu)", (unsigned long long)(base + result.offset));
        fputc('\n', stderr);
    } else if ((result.len && fwrite(result.data, 1, result.len, stdout) != result.len) ||
               ((record || op == PB_INSPECT) && op != PB_VALIDATE && putchar('\n') == EOF) ||
               fflush(stdout)) {
        fputs("pb-json: output write failed\n", stderr);
        status = 1;
    }
    pb_json_release(&result);
    return status != 0;
}

static int read_input(FILE *in, int op, const char *pointer, bool lines) {
    char *buf = NULL;
    size_t len = 0, cap = 0;
    uint64_t number = 0, base = 0;
    int rc = 0;
    for (;;) {
        int ch = getc(in);
        if (ch == EOF && ferror(in)) {
            fputs("pb-json: input read failed\n", stderr);
            rc = 1;
            break;
        }
        if (ch == EOF || (lines && ch == '\n')) {
            if (ch == EOF && lines && !len) break;
            rc = process(op, buf, len, pointer, lines ? ++number : 0, base);
            if (rc || ch == EOF) break;
            base += (uint64_t)len + 1;
            len = 0;
            continue;
        }
        if (len == cap) {
            size_t next = cap ? cap * 2 : 4096;
            char *p = next > cap ? realloc(buf, next) : NULL;
            if (!p) {
                fputs("pb-json: input too large\n", stderr);
                rc = 1;
                break;
            }
            buf = p;
            cap = next;
        }
        buf[len++] = (char)ch;
    }
    free(buf);
    return rc;
}

int main(int argc, char **argv) {
    const char *pointer = NULL, *path = NULL;
    int op = -1, framing = -1;
    bool literal = false, positional = false;
    for (int i = 1; i < argc; ++i) {
        const char *arg = argv[i];
        if (!positional && !strcmp(arg, "--")) positional = true;
        else if (!positional && !strcmp(arg, "--help")) return fputs(usage, stdout) < 0;
        else if (!positional && !strcmp(arg, "--about"))
            return puts("pb-json 0.1.0 | PrintableBinary JSON values | PF=wasi-wasm32") < 0;
        else if (!positional && !strcmp(arg, "--literal-tags")) literal = true;
        else if (!positional && !strcmp(arg, "--pointer")) {
            if (pointer || ++i == argc) goto bad;
            pointer = argv[i];
        } else if (!positional && (!strcmp(arg, "--lines") || !strcmp(arg, "--document"))) {
            if (framing != -1) goto bad;
            framing = !strcmp(arg, "--lines");
        } else if (!positional && arg[0] == '-' && arg[1]) goto bad;
        else if (op == -1) {
            if (!strcmp(arg, "encode")) op = PB_ENCODE;
            else if (!strcmp(arg, "decode")) op = PB_DECODE;
            else if (!strcmp(arg, "validate")) op = PB_VALIDATE;
            else if (!strcmp(arg, "inspect")) op = PB_INSPECT;
            else if (!strcmp(arg, "extract")) op = PB_EXTRACT;
            else goto bad;
        } else if (!path) path = arg;
        else goto bad;
    }
    if (!path) path = "-";
    if (framing == -1) framing = ends(path, ".jsonl") || ends(path, ".ndjson");
    if (op == -1 || (literal && op != PB_ENCODE) || (pointer && op != PB_EXTRACT) ||
        (framing && op == PB_EXTRACT)) goto bad;
    FILE *in = !strcmp(path, "-") ? stdin : fopen(path, "rb");
    if (!in) {
        fputs("pb-json: cannot open input, check WASI preopens\n", stderr);
        return 1;
    }
    int rc = read_input(in, literal ? PB_ENCODE_LITERAL : op, pointer, framing);
    if (in != stdin && fclose(in)) return 1;
    return rc;
bad:
    fputs(usage, stderr);
    return 2;
}
