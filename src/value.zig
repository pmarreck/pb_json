const std = @import("std");
const pb = @import("printable_binary");
const marker = pb.textual.marker;
const byte_tag = marker ++ "ρΒ1_";
const text_tag = pb.textual.tag;

pub const Mode = enum { encode, literal, decode, extract };
pub const Kind = enum { text, bytewise, textual };
pub const Value = struct { bytes: []const u8, kind: Kind = .text };
pub const Problem = struct {
    offset: usize = 0,
    reason: []const u8 = "invalid input",

    pub fn fail(self: *Problem, offset: usize, reason: []const u8) error{Invalid} {
        self.* = .{ .offset = offset, .reason = reason };
        return error.Invalid;
    }
};

fn active(b: u8) bool {
    return b < 32 or b == '"' or b == '\\';
}

const glyphs = std.StaticStringMap(u8).initComptime(blk: {
    var pairs: [34]struct { []const u8, u8 } = undefined;
    var n = 0;
    for (pb.character_map, 0..) |glyph, i| {
        if (active(@intCast(i))) {
            pairs[n] = .{ glyph, @intCast(i) };
            n += 1;
        }
    }
    if (n != pairs.len) @compileError("incomplete PB JSON map");
    break :blk pairs;
});

// Abort on the first upstream diagnostic. Never return recovered bytes.
const Strict = struct {
    problem: *Problem,
    pub fn event(self: *Strict, e: pb.recovery.ErrorEvent) error{Invalid}!void {
        return self.problem.fail(text_tag.len + e.input_offset, "invalid or noncanonical PB payload");
    }
};

pub fn convert(a: std.mem.Allocator, input: []const u8, mode: Mode, problem: *Problem) !Value {
    const view = std.unicode.Utf8View.init(input) catch return problem.fail(0, "invalid UTF-8");
    if (mode != .literal and std.mem.startsWith(u8, input, marker ++ "ρ")) {
        const is_text = std.mem.startsWith(u8, input, text_tag);
        if (!is_text and !std.mem.startsWith(u8, input, byte_tag))
            return problem.fail(0, "invalid PB tag, expected bytewise or textual v1");
        const payload = input[text_tag.len..];
        var strict = Strict{ .problem = problem };
        const decoded = if (is_text)
            try pb.recovery.decodeTextualPayload(a, payload, &strict)
        else
            try pb.recovery.decodeBytewise(a, payload, .{}, &strict);
        return .{
            .bytes = if (mode == .extract) decoded.bytes else input,
            .kind = if (is_text) .textual else .bytewise,
        };
    }
    var iter = view.iterator();
    var out: std.ArrayList(u8) = .empty;
    while (iter.nextCodepointSlice()) |unit| {
        const offset = iter.i - unit.len;
        const marked = std.mem.eql(u8, unit, marker);
        const glyph = glyphs.get(unit);
        if (mode == .decode or mode == .extract) {
            if (marked) {
                const next = iter.nextCodepointSlice() orelse return problem.fail(offset, "invalid dangling PB quote");
                if (!glyphs.has(next) and !std.mem.eql(u8, next, marker))
                    return problem.fail(offset, "invalid PB quote, expected a replacement glyph or U+F000");
                try out.appendSlice(a, next);
            } else if (glyph) |b| {
                try out.append(a, b);
            } else if (active(unit[0])) {
                return problem.fail(offset, "invalid unencoded control, quote or backslash in PB text");
            } else try out.appendSlice(a, unit);
        } else if (active(unit[0])) {
            try out.appendSlice(a, pb.character_map[unit[0]]);
        } else {
            if (marked or glyph != null) try out.appendSlice(a, marker);
            try out.appendSlice(a, unit);
        }
    }
    if (mode == .extract) {
        for (out.items) |byte| {
            if (byte >= 128) return problem.fail(0, "invalid extraction target, expected ASCII text or a tagged value");
        }
    }
    return .{ .bytes = out.items };
}
