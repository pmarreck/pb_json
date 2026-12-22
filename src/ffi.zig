const std = @import("std");
const c = @cImport({
    @cInclude("pb_json.h");
    @cInclude("adapter.h");
    @cInclude("stdlib.h");
});
export fn pb_json_alloc(n: usize) ?*anyopaque {
    return c.malloc(n);
}
export fn pb_json_free(ptr: ?*anyopaque) void {
    c.free(ptr);
}
export fn pb_json_release(out: *c.pb_json_result) void {
    c.free(out.data);
    out.* = std.mem.zeroes(c.pb_json_result);
}

const value = @import("value.zig");
const Frame = struct {
    left: usize,
    names: ?std.StringHashMapUnmanaged(void),
};

// Only locate spans in already validated JSON. yyjson handles all syntax.
fn stringEnd(source: []const u8, start: usize) usize {
    var i = start + 1;
    while (source[i] != '"') i += if (source[i] == '\\') @as(usize, 2) else 1;
    return i + 1;
}

// Align a decoded scalar boundary with its spelling in the original token.
// A four-byte scalar written with Unicode escapes consumes two surrogates.
fn sourceOffset(source: []const u8, start: usize, text: []const u8, offset: usize) usize {
    var i = start + 1;
    var j: usize = 0;
    while (j < offset) {
        const n = std.unicode.utf8ByteSequenceLength(text[j]) catch unreachable;
        if (source[i] != '\\') {
            i += n;
        } else if (source[i + 1] != 'u') {
            i += 2;
        } else {
            i += if (n == 4) @as(usize, 12) else 6;
        }
        j += n;
    }
    return i;
}

fn transform(a: std.mem.Allocator, op: c_int, input: []const u8, pointer: []const u8, issue: *value.Problem, tagged: *bool) ![]const u8 {
    const mode: value.Mode = switch (op) {
        c.PB_ENCODE, c.PB_VALUE_ENCODE => .encode,
        c.PB_ENCODE_LITERAL, c.PB_VALUE_ENCODE_LITERAL => .literal,
        c.PB_VALUE_EXTRACT => .extract,
        else => .decode,
    };
    if (op >= c.PB_VALUE_ENCODE and op <= c.PB_VALUE_ENCODE_LITERAL) {
        const result = try value.convert(a, input, mode, issue);
        tagged.* = mode == .extract and result.kind != .text;
        return result.bytes;
    }

    var count: usize = 0;
    var why: [*c]const u8 = null;
    const doc = c.pj_parse(input.ptr, input.len, &issue.offset, &count, &why) orelse {
        issue.reason = std.mem.span(why);
        return error.Json;
    };
    defer c.pj_close(doc);
    // Lookup and traversal borrow the same yyjson string. Remember its
    // opening quote so an extraction error identifies the selected token.
    var target_len: usize = 0;
    const target = if (op == c.PB_EXTRACT or op == c.PB_EXTRACT_TAGGED)
        c.pj_lookup(doc, pointer.ptr, pointer.len, &target_len)
    else
        null;
    var target_start: usize = 0;
    var stats = std.EnumArray(value.Kind, usize).initFill(0);
    var stack: std.ArrayList(Frame) = .empty;
    var out: std.ArrayList(u8) = .empty;
    var cursor: usize = 0;
    var first: usize = 0;
    const writing = op == c.PB_ENCODE or op == c.PB_ENCODE_LITERAL or op == c.PB_DECODE;

    for (0..count) |i| {
        var token: c.pj_token = undefined;
        c.pj_get(doc, i, &token);
        var names: ?*std.StringHashMapUnmanaged(void) = null;
        if (stack.items.len != 0) {
            const parent = &stack.items[stack.items.len - 1];
            if (parent.left % 2 == 0) {
                if (parent.names) |*map| names = map;
            }
            parent.left -= 1;
            if (parent.left == 0) _ = stack.pop();
        }
        switch (token.kind) {
            c.PJ_OBJECT, c.PJ_ARRAY => {
                if (token.size == 0) continue;
                const object = token.kind == c.PJ_OBJECT;
                try stack.append(a, .{
                    .left = if (object) token.size * 2 else token.size,
                    .names = if (object) .empty else null,
                });
            },
            c.PJ_STRING => {
                const start = std.mem.indexOfScalarPos(u8, input, cursor, '"') orelse unreachable;
                cursor = stringEnd(input, start);
                const text = token.data[0..token.size];
                if (names) |map| {
                    if ((try map.getOrPut(a, text)).found_existing)
                        return issue.fail(start, "duplicate key in object");
                    continue;
                }
                if (target == token.data) target_start = start;
                var scratch = std.heap.ArenaAllocator.init(std.heap.c_allocator);
                defer scratch.deinit();
                const result = value.convert(scratch.allocator(), text, mode, issue) catch |err| {
                    if (err == error.Invalid) issue.offset = sourceOffset(input, start, text, issue.offset);
                    return err;
                };
                stats.getPtr(result.kind).* += 1;
                if (writing and !std.mem.eql(u8, result.bytes, text)) {
                    var len: usize = 0;
                    const quoted = c.pj_quote(result.bytes.ptr, result.bytes.len, &len) orelse return error.OutOfMemory;
                    defer c.pj_release(quoted);
                    try out.appendSlice(a, input[first..start]);
                    try out.appendSlice(a, quoted[0..len]);
                    first = cursor;
                }
            },
            else => {},
        }
    }
    switch (op) {
        c.PB_VALIDATE => return "",
        c.PB_INSPECT => return std.fmt.allocPrint(a, "{{\"text\":{d},\"bytewise\":{d},\"textual\":{d}}}", .{
            stats.get(.text), stats.get(.bytewise), stats.get(.textual),
        }),
        c.PB_EXTRACT, c.PB_EXTRACT_TAGGED => {
            const text = target orelse return error.Pointer;
            const selected = value.convert(a, text[0..target_len], .extract, issue) catch |err| {
                issue.offset = target_start;
                return err;
            };
            tagged.* = selected.kind != .text;
            if (!tagged.* and op == c.PB_EXTRACT_TAGGED)
                return issue.fail(target_start, "invalid extraction target, expected a tagged value");
            return selected.bytes;
        },
        else => {
            if (first == 0) return input;
            try out.appendSlice(a, input[first..]);
            return out.items;
        },
    }
}

fn locate(out: *c.pb_json_result, input: []const u8, offset: usize) void {
    out.offset = @min(input.len, offset);
    out.line = 1;
    out.column = 1;
    for (input[0..out.offset], 0..) |b, i| {
        if (b == '\n' or b == '\r') {
            if (b != '\n' or i == 0 or input[i - 1] != '\r') out.line += 1;
            out.column = 1;
        } else if (b & 0xc0 != 0x80) out.column += 1;
    }
}

export fn pb_json_process(op: c_int, data: ?[*]const u8, len: usize, path: ?[*]const u8, path_len: usize, dest: ?*c.pb_json_result) c_int {
    return pb_json_process_info(op, data, len, path, path_len, dest, null);
}

export fn pb_json_process_info(op: c_int, data: ?[*]const u8, len: usize, path: ?[*]const u8, path_len: usize, dest: ?*c.pb_json_result, tagged_out: ?*c_int) c_int {
    if (tagged_out) |flag| flag.* = 0;
    const out = dest orelse return 2;
    out.* = std.mem.zeroes(c.pb_json_result);
    if ((data == null and len != 0) or (path == null and path_len != 0) or
        (path_len != 0 and op != c.PB_EXTRACT and op != c.PB_EXTRACT_TAGGED) or op < 0 or op > c.PB_EXTRACT_TAGGED) return 2;
    const input = if (data) |p| p[0..len] else "";
    const pointer = if (path) |p| p[0..path_len] else "";
    var arena = std.heap.ArenaAllocator.init(std.heap.c_allocator);
    defer arena.deinit();
    var issue = value.Problem{};
    var status: c_int = 0;
    var tagged = false;
    const result = transform(arena.allocator(), op, input, pointer, &issue, &tagged) catch |err| blk: {
        if (err == error.OutOfMemory or err == error.Overflow) return 3;
        status = 1;
        if (err == error.Pointer) break :blk "invalid extraction target, JSON Pointer must select a string";
        locate(out, input, issue.offset);
        break :blk std.fmt.allocPrint(arena.allocator(), "{s} at byte {d} (line {d}, column {d}): {s}", .{
            if (err == error.Json) "invalid JSON" else "invalid PB", out.offset, out.line, out.column, issue.reason,
        }) catch return 3;
    };
    if (result.len != 0) {
        out.data = @ptrCast(c.malloc(result.len) orelse return 3);
        @memcpy(out.data[0..result.len], result);
        out.len = result.len;
    }
    if (tagged_out) |flag| flag.* = @intFromBool(tagged and status == 0);
    return status;
}
