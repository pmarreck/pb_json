local json = require("pb_json")
local plain = [=[  { "雪\n": ["a\n",{"\u00e9": "C:\\x\""}, ["¶", "\u0000", "🚀"]],
  "nums" : [9007199254740993,-0,1.2300,1e+9999], "other":[true,false,null,{},[]] } ]=]
local wire = [=[  { "雪\n": ["a¶",{"\u00e9": "C:⧷xˮ"}, ["¶", "·", "🚀"]],
  "nums" : [9007199254740993,-0,1.2300,1e+9999], "other":[true,false,null,{},[]] } ]=]
assert(json.encode(plain) == wire, "nested values, key spelling and layout")
assert(json.decode(wire) == plain)
assert(json.validate(wire))
assert(json.encode([=["\n"]=]) == '"¶"')
assert(json.decode('"¶"') == [=["\n"]=])
assert(json.encode([=["\"\\" ]=]) == '"ˮ⧷" ')
assert(json.decode([=["\uf000¶"]=]) == '"¶"')
assert(json.encode([=[{"\u0000":"\u0000a","":0}]=]) == [=[{"\u0000":"·a","":0}]=])
assert(json.encode([=[{"\"":"x","\\":"a","n":1,"nested":{"n":true}}]=]) ==
    [=[{"\"":"x","\\":"a","n":1,"nested":{"n":true}}]=])
local tags = [=[{"a/b":[0,"\uf000ρΒ1_·Ż"],"~":"\uf000ρΤ1_雪¶","s":"x"}]=]
assert(json.extract(tags, "/a~1b/1") == "\0\255")
assert(json.extract(tags, "/~0") == "雪\n")
assert(json.extract([=["\uf000ρΒ1_"]=]) == "")
local counts = json.inspect(tags)
assert(counts.text == 1 and counts.textual == 1 and counts.bytewise == 1)
assert(json.encode(tags) == tags and json.decode(tags) == tags)
assert(json.encode([=["\uf000ρΒ1_¶"]=], true) == '"ρΒ1_¶"')
local function rejects(fn, input, pattern, ptr)
    local ok, message = pcall(fn, input, ptr)
    assert(not ok and message:match(pattern) and not message:find("SECRET"), tostring(message))
end
for _, doc in ipairs({'{"SECRET":1,"SECRET":2}', [=[{"z":[{"a":0,"\u0061":1}]}]=],
    [=[{"\u0000x":0,"\u0000x":2}]=], [=[{"🚀":0,"\ud83d\ude80":1}]=]}) do
    for _, fn in ipairs({json.encode,json.decode,json.validate,json.inspect,json.extract}) do
        rejects(fn, doc, "duplicate")
    end
end
for _, doc in ipairs({"", " ", "null true", "0\0", "01", "NaN", "[,]", "/*x*/0", "[1,]",
    '"\xff"', '"\n"', [=["\ud800"]=], [=["\udc00"]=], '{"SECRET":'}) do
    rejects(json.encode, doc, "JSON")
end
rejects(json.validate, [=[{"SECRET":"\n"}]=], "invalid")
assert(json.extract(tags, "/s") == "x")
assert(not pcall(json.extract, tags, "/s", true))
assert(json.extract('{"path":"⧷⧷srv⧷logs⧷a"}', "/path") == [=[\\srv\logs\a]=])
rejects(json.extract, '"雪"', "ASCII")
rejects(json.extract, tags, "target", "/missing")
rejects(json.extract, [=[["\uf000ρΒ1_A","\uf000ρΒ1_!"]]=], "invalid", "/0")
local deep = ("["):rep(5000) .. '"¶"' .. ("]"):rep(5000)
assert(json.decode(deep) == deep:gsub("¶", "\\n"))
print("document codec passed")
