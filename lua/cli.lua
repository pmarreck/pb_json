-- Both native LuaJIT and WASI Lua run this exact chunk. The host supplies
-- arg, about, operation IDs from pb_json.h and the length-aware stream driver.
local help = [=[Usage: pb-json COMMAND [OPTIONS] [FILE|-]
  encode       Convert ordinary JSON to PB JSON
  decode       Restore ordinary JSON and retain tagged strings
  validate     Check strict PB JSON without writing output
  inspect      Count text and tagged values as JSON
  extract      Write decoded ASCII text or the raw bytes of a tagged value

  --literal-tags    Encode all strings as literal text
  --pointer PATH    Extract by JSON Pointer (default is the root)
  --tagged-only     Require a tag even for ASCII extraction
  --lines           Process one JSON value per line
  --document        Process a single document
  --help, --about   Show usage or build details

Read stdin by default. File names ending in .jsonl or .ndjson select
lines unless overridden. Extraction requires single-document input.
]=]

local function usage(message)
    return 2, "pb-json: " .. message .. "\n" .. help
end

local command, path, pointer, framing, literal, tagged, positional
local i = 1
while i <= #arg do
    local a = arg[i]
    if not positional and a == "--" then
        positional = true
    elseif not positional and a == "--help" then
        return 0, help
    elseif not positional and a == "--about" then
        return 0, about .. "\n"
    elseif not positional and a == "--pointer" then
        i = i + 1
        if pointer or not arg[i] then return usage("expected one JSON Pointer") end
        pointer = arg[i]
    elseif not positional and a == "--literal-tags" then
        literal = true
    elseif not positional and a == "--tagged-only" then
        tagged = true
    elseif not positional and (a == "--lines" or a == "--document") then
        if framing then return usage("choose one input format") end
        framing = a
    elseif not positional and a ~= "-" and a:sub(1, 1) == "-" then
        return usage("unknown option")
    elseif not command then
        command = a
    elseif not path then
        path = a
    else
        return usage("expected one input")
    end
    i = i + 1
end

local commands = {
    encode = literal and PB_ENCODE_LITERAL or PB_ENCODE,
    decode = PB_DECODE,
    inspect = PB_INSPECT,
    validate = PB_VALIDATE,
    extract = tagged and PB_EXTRACT_TAGGED or PB_EXTRACT
}
local op = commands[command]
if not op then return usage("expected a command") end
if literal and command ~= "encode" then return usage("--literal-tags requires encode") end
if pointer and command ~= "extract" then return usage("--pointer requires extract") end
if tagged and command ~= "extract" then return usage("--tagged-only requires extract") end
path = path or "-"
local lines = framing == "--lines" or
    (not framing and (path:match("%.jsonl$") or path:match("%.ndjson$")))
if lines and command == "extract" then
    return usage("extract requires one document, lines selected by " .. (framing or "filename"))
end
return run(op, path, pointer, lines)
