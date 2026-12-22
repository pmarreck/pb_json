-- Single decoded JSON string in, single decoded JSON string out.
-- No JSON parser, file handles, or native adapter required.
local pb = require("printable_binary")
local buffer = require("string.buffer")
local M = {}
local marker = "\xef\x80\x80"
local namespace = marker .. "ρ"
local encode, decode = {}, {}
for byte = 0, 92 do
    if byte < 32 or byte == 34 or byte == 92 then
        local c = string.char(byte)
        local glyph = pb.encode(c)
        assert(glyph ~= marker and not decode[glyph])
        encode[c], decode[glyph] = glyph, c
    end
end

-- A parser supplying decoded strings may have a permissive Unicode policy.
local function scalar(s, i)
    local a, b, c, d = s:byte(i, i + 3)
    if a < 128 then return i + 1 end
    if a >= 0xc2 and a <= 0xf4 and b and b >= 128 and b < 192 then
        if a < 0xe0 then return i + 2 end
        if c and c >= 128 and c < 192 then
            if a < 0xf0 then
                if not (a == 0xe0 and b < 160 or a == 0xed and b >= 160) then
                    return i + 3
                end
            elseif d and d >= 128 and d < 192
                and not (a == 0xf0 and b < 144 or a == 0xf4 and b >= 144) then
                return i + 4
            end
        end
    end
    error("invalid UTF-8 at byte " .. (i-1), 0)
end

local function tagged(s)
    if s:sub(1, #namespace) ~= namespace then return end
    local tag = s:sub(1, #pb.textual_tag)
    local textual = tag == pb.textual_tag
    if not textual and tag ~= pb.bytewise_tag then error("invalid PB tag", 0) end
    local payload = s:sub(#tag + 1)
    local options = textual and {textual=true, untagged=true} or {}
    local ok, raw = pcall(pb.decode_strict, payload, options)
    if not ok or pb.encode(raw, options) ~= payload then
        error("invalid PB payload", 0)
    end
    return raw, textual and "textual" or "bytewise"
end

local function transform(s, reading, literal)
    if not literal then
        local bytes, kind = tagged(s)
        if bytes then return s, kind end
    end
    local i, first, out = 1, 1
    local quoted = false
    while i <= #s do
        local j = s:find('[%z\1-\31"\\\128-\255]', i)
        if quoted and j ~= i then error("invalid PB quote", 0) end
        if not j then break end
        i = scalar(s, j)
        local unit = s:sub(j, i-1)
        local replacement
        if reading then
            if quoted then
                if unit ~= marker and not decode[unit] then error("invalid PB quote", 0) end
                quoted = false
            elseif unit == marker then
                quoted, replacement = true, ""
            elseif encode[unit] then
                error("invalid unencoded character", 0)
            else
                replacement = decode[unit]
            end
        elseif decode[unit] or unit == marker then
            replacement = marker .. unit
        else
            replacement = encode[unit]
        end
        if replacement then
            out = out or buffer.new(#s)
            out:put(s:sub(first, j-1), replacement)
            first = i
        end
    end
    if quoted then error("invalid dangling PB quote", 0) end
    if out then return out:put(s:sub(first)):tostring(), "text" end
    return s, "text"
end

function M.encode(s, literal)
    -- A nested call can pass the decoder’s second result as another argument.
    return transform(s, false, literal == true)
end

function M.decode(s)
    return transform(s, true)
end

function M.extract(s, tagged_only)
    local bytes = tagged(s)
    if bytes then return bytes end
    if tagged_only == true then error("invalid extraction target, expected a tagged value", 0) end
    local text = M.decode(s)
    if text:find("[\128-\255]") then error("invalid extraction target, expected ASCII text or a tagged value", 0) end
    return text
end

return M
