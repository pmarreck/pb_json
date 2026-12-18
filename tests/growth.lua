-- Count actual traversal and search operations inside this test process.
-- Model: linear visits in DOM size, linear search distance in input bytes.
local api = require("pb_json_native")
local calls, distance
package.loaded.pb_json_native = setmetatable({
    pj_get = function(...)
        calls = calls + 1
        return api.pj_get(...)
    end,
}, {__index=api})
local doc = require("pb_json")
local find = string.find
function string.find(s, pattern, start, plain)
    local i, j = find(s, pattern, start, plain)
    distance = distance + (j or #s) - (start or 1) + 1
    return i, j
end

local function sweep(name, make)
    local previous
    for _, n in ipairs({128, 256, 512, 1024}) do
        local plain, wire, count = make(n)
        calls, distance = 0, 0
        assert(doc.encode(plain) == wire)
        assert(doc.decode(wire) == plain)
        assert(calls == 2*count)
        assert(distance >= n and distance <= 2*(#plain + #wire))
        if previous then assert(distance <= 2*previous + 2) end
        previous = distance
        print(name, n, calls, distance)
    end
end

sweep("array", function(n)
    return "[" .. ('"a\\n",'):rep(n) .. '0]', "[" .. ('"a¶",'):rep(n) .. '0]', n+2
end)
sweep("escaped quotes", function(n)
    return '"' .. ('\\"'):rep(n) .. '"', '"' .. ("ˮ"):rep(n) .. '"', 1
end)
sweep("nested keys", function(n)
    local prefix, suffix = ('{"x":'):rep(n), (',"y":[]}'):rep(n)
    return prefix .. '"a\\n"' .. suffix, prefix .. '"a¶"' .. suffix, n*4+1
end)
