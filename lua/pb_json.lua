local ffi = require("ffi")
local buffer = require("string.buffer")
local native = require("pb_json_native")
local value = require("pb_json_value")
local M = {}

-- yyjson already validated and decoded every token. Locate just the original
-- quoted spans in order so we can splice changes without serializing the tree.
local function span(source, cursor)
    local start = assert(source:find('"', cursor, true))
    local i = start + 1
    while true do
        i = assert(source:find('["\\]', i))
        if source:byte(i) == 34 then return start, i end
        i = i + 2
    end
end

local function quote(text, size)
    local p = native.pj_quote(text, #text, size)
    if p == nil then error("JSON quotation failed", 0) end
    ffi.gc(p, native.pj_release)
    local result = ffi.string(p, size[0])
    native.pj_release(ffi.gc(p, nil))
    return result
end

local function walk(doc, count, source, mode, option)
    local token = ffi.new("pj_token[1]")
    local size = ffi.new("size_t[1]")
    local stack = {}
    local stats = {text=0, bytewise=0, textual=0}
    local writing = mode == "encode" or mode == "decode"
    local convert = mode == "encode" and value.encode or value.decode
    local cursor, first, out = 1, 1

    for index = 0, count-1 do
        native.pj_get(doc, index, token)
        local kind, n = token[0].kind, tonumber(token[0].size)
        local parent = stack[#stack]
        local key = parent and parent.names and parent.left % 2 == 0
        if parent then
            parent.left = parent.left - 1
            if parent.left == 0 then stack[#stack] = nil end
        end
        if kind == native.PJ_OBJECT and n > 0 then
            stack[#stack+1] = {left=n*2, names={}}
        elseif kind == native.PJ_ARRAY and n > 0 then
            stack[#stack+1] = {left=n}
        elseif kind == native.PJ_STRING then
            local start, stop = span(source, cursor)
            cursor = stop + 1
            local text = ffi.string(token[0].data, n)
            if key then
                if parent.names[text] then
                    error("duplicate key at byte " .. (start-1), 0)
                end
                parent.names[text] = true
            else
                local ok, result, category = pcall(convert, text, option)
                if not ok then
                    error("invalid PB value at byte " .. (start-1) .. " (" .. result .. ")", 0)
                end
                stats[category] = stats[category] + 1
                if writing and result ~= text then
                    out = out or buffer.new(#source)
                    out:put(source:sub(first, start-1), quote(result, size))
                    first = cursor
                end
            end
        end
    end

    if mode == "inspect" then return stats end
    if mode == "extract" or mode == "tagged" then
        local p = native.pj_lookup(doc, option, #option, size)
        if p == nil then error("invalid extraction target", 0) end
        return value.extract(ffi.string(p, size[0]), mode == "tagged")
    end
    if out then return out:put(source:sub(first)):tostring() end
    return source
end

local function process(source, mode, option)
    assert(type(source) == "string", "expected JSON string")
    local pos, count = ffi.new("size_t[1]"), ffi.new("size_t[1]")
    local why = ffi.new("const char *[1]")
    local doc = native.pj_parse(source, #source, pos, count, why)
    if doc == nil then error("invalid JSON at byte " .. tonumber(pos[0]) .. " (" .. ffi.string(why[0]) .. ")", 0) end
    ffi.gc(doc, native.pj_close)
    local ok, result = pcall(walk, doc, tonumber(count[0]), source, mode, option)
    native.pj_close(ffi.gc(doc, nil))
    if not ok then error(result, 0) end
    return result
end

function M.encode(source, literal) return process(source, "encode", literal) end
function M.decode(source) return process(source, "decode") end
function M.validate(source, stream_base)
    assert(type(source) == "string", "expected JSON string")
    local out = ffi.new("pb_json_result[1]")
    local status = native.pb_json_process(native.PB_VALIDATE, source, #source, nil, 0, out)
    if status == 0 then return true end
    local reason = out[0].data ~= nil and ffi.string(out[0].data, out[0].len) or "validation failed"
    local offset = tonumber(out[0].offset)
    native.pb_json_release(out)
    if stream_base then reason = reason .. " (stream byte " .. (stream_base + offset) .. ")" end
    error(reason, 0)
end
function M.inspect(source) return process(source, "inspect") end
function M.extract(source, pointer, tagged_only)
    assert(pointer == nil or type(pointer) == "string", "expected JSON Pointer")
    return process(source, tagged_only == true and "tagged" or "extract", pointer or "")
end

return M
