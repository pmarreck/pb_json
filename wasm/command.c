// Same executable entry point, input reader, Lua command and Zig library
// on both targets. No user input is evaluated as Lua.
#include <pb_json.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <lua.h>
#include <lauxlib.h>
#include <lualib.h>
#include "cli.h"

static int tagged_output;
#ifdef __wasm__
__attribute__((export_name("pb_json_binary_output")))
int pb_json_binary_output(void) { return tagged_output; }
#endif

static int process(int op, const char *data, size_t len, const char *pointer,
                   uint64_t record, uint64_t base) {
    pb_json_result result;
    int status = pb_json_process_info(op, data, len, pointer, pointer ? strlen(pointer) : 0, &result, &tagged_output);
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

static int run(lua_State *L) {
    int op = (int)lua_tointeger(L, 1);
    const char *path = lua_tostring(L, 2);
    const char *pointer = lua_tostring(L, 3);
    FILE *input = !strcmp(path, "-") ? stdin : fopen(path, "rb");
    int rc = 1;
    if (input) {
        rc = read_input(input, op, pointer, lua_toboolean(L, 4));
        if (input != stdin && fclose(input)) {
            fputs("pb-json: input close failed\n", stderr);
            rc = 1;
        }
    } else fputs("pb-json: cannot open input\n", stderr);
    lua_pushinteger(L, rc);
    return 1;
}

int main(int argc, char **argv) {
    lua_State *L = luaL_newstate();
    if (!L) return 1;
    lua_pushcfunction(L, luaopen_string);
    lua_pushliteral(L, "string");
    lua_call(L, 1, 1);
    lua_setglobal(L, "string");
    lua_newtable(L);
    for (int i = 1; i < argc; ++i) {
        lua_pushstring(L, argv[i]);
        lua_rawseti(L, -2, i);
    }
    lua_setglobal(L, "arg");
    lua_pushliteral(L, PB_ABOUT);
    lua_setglobal(L, "about");
#define OP(name) lua_pushinteger(L, name); lua_setglobal(L, #name)
    OP(PB_ENCODE);
    OP(PB_ENCODE_LITERAL);
    OP(PB_DECODE);
    OP(PB_VALIDATE);
    OP(PB_INSPECT);
    OP(PB_EXTRACT);
    OP(PB_EXTRACT_TAGGED);
#undef OP
    lua_pushcfunction(L, run);
    lua_setglobal(L, "run");
    if (luaL_loadbuffer(L, PB_SOURCE, sizeof(PB_SOURCE) - 1, "@cli.lua")) {
        fputs("pb-json: could not load command\n", stderr);
        lua_close(L);
        return 1;
    }
    lua_call(L, 0, 2);
    int rc = (int)lua_tointeger(L, -2);
    size_t len;
    const char *message = lua_tolstring(L, -1, &len);
    FILE *out = rc ? stderr : stdout;
    if (message && (fwrite(message, 1, len, out) != len || fflush(out))) rc = 1;
    lua_close(L);
    return rc;
}
