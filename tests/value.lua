local v = require("pb_json_value")
local pb = require("printable_binary")
local marker = "\xef\x80\x80"
local B, T = marker .. "ρΒ1_", marker .. "ρΤ1_"
local function rejects(fn, input)
    local ok, message = pcall(fn, input)
    assert(not ok and message:find("invalid", 1, true), "expected rejection")
end

assert(v.encode("\n¶") == "¶" .. marker .. "¶", "newline and literal paragraph")
assert(v.decode("¶" .. marker .. "¶") == "\n¶")
assert(v.encode('C:\\x"') == "C:⧷xˮ")
local text = "https://ex.am/ple?q=a+b&z=ü 12:00:00Z / 雪 🧑‍🚀 é ρΒ1_A ␣ Ż"
assert(v.encode(text) == text and v.decode(text) == text)
for byte = 0, 127 do
    local c = string.char(byte)
    local active = byte < 32 or c == '"' or c == "\\"
    local glyph = pb.encode(c)
    assert(v.encode(c) == (active and glyph or c))
    assert(v.decode(v.encode(c)) == c)
    if active then
        assert(v.encode(glyph) == marker .. glyph)
        assert(v.decode(marker .. glyph) == glyph)
        rejects(v.decode, c)
    end
end
assert(v.decode(marker .. marker) == marker)
for _, s in ipairs({marker, marker .. "x", marker .. "Ż", marker .. "␣"}) do
    rejects(v.decode, s)
end
for _, s in ipairs({"\xff", "\x80", "\xc0\xaf", "\xed\xa0\x80", "\xf4\x90\x80\x80", "\xe2\x82"}) do
    rejects(v.encode, s)
    rejects(v.decode, s)
end
local all = {}
for i = 0, 255 do all[i+1] = string.char(i) end
all = table.concat(all)
for _, raw in ipairs({"", all, "\0\255", "¶\n" .. marker, "雪", "\xf0\x9f"}) do
    for _, tag in ipairs({B, T}) do
        local wire = tag == B and B .. pb.encode(raw) or pb.encode(raw, {textual=true})
        assert(v.encode(wire) == wire and v.decode(wire) == wire)
        assert(v.extract(wire) == raw)
        local literal = v.encode(wire, true)
        assert(literal:sub(1, #tag + #marker) == marker .. tag)
        assert(v.decode(literal) == wire)
    end
end
assert(v.encode(B .. "¶", true) == marker .. B .. marker .. "¶")
assert(v.extract(B .. "·Ż") == "\0\255")
assert(v.extract(T .. "¶") == "\n")
assert(v.extract("ABC") == "ABC")
assert(not pcall(v.extract, "ABC", true))
assert(v.extract("⧷⧷srv⧷logs⧷a") == [=[\\srv\logs\a]=])
rejects(v.extract, "雪")
for _, bad in ipairs({B .. " ", B .. "🙂", T .. marker, T .. pb.encode("中"),
    B .. marker .. "/ρΒ", marker .. "ρΒ_", marker .. "ρΒ2_", marker .. "ρΤ1", marker .. "ρX"}) do
    for _, fn in ipairs({v.encode, v.decode, v.extract}) do rejects(fn, bad) end
    assert(v.decode(v.encode(bad, true)) == bad)
end
local tagged = B .. "·Ż"
assert(v.encode(v.decode(tagged)) == tagged, "chained tag must not be doubled")
print("value codec passed")
