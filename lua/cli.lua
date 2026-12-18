-- The flake supplies package.path and the one-line 'about' string.
local json = require("pb_json")
local help = [=[Usage: pb-json COMMAND [OPTIONS] [FILE|-]
  encode       Convert ordinary JSON to PB JSON
  decode       Restore ordinary JSON and retain tagged strings
  validate     Check strict PB JSON without writing output
  inspect      Count text and tagged values as JSON
  extract      Write one tagged payload as raw bytes

  --literal-tags    Encode all strings as literal text
  --pointer PATH    Extract by JSON Pointer (default is the root)
  --lines           Process one JSON value per line
  --document        Process a single document
  --help, --about   Show usage or build details

Read stdin by default. File names ending in .jsonl or .ndjson select
lines unless overridden. Extraction requires single-document input.
]=]

local function fail(message, code)
    io.stderr:write("pb-json: ", message, "\n")
    os.exit(code or 1)
end

local function usage(message)
    fail(message .. " (see --help)", 2)
end

local function write(s)
    if not io.stdout:write(s) then fail("output write failed") end
end

local function flush()
    if not io.stdout:flush() then fail("output flush failed") end
end

local command, path, pointer, framing, literal, positional
local i = 1
while i <= #arg do
    local a = arg[i]
    if not positional and a == "--" then
        positional = true
    elseif not positional and a == "--help" then
        write(help)
        flush()
        return
    elseif not positional and a == "--about" then
        write(about .. "\n")
        flush()
        return
    elseif not positional and a == "--pointer" then
        i = i + 1
        if pointer or not arg[i] then usage("expected one JSON Pointer") end
        pointer = arg[i]
    elseif not positional and a == "--literal-tags" then
        literal = true
    elseif not positional and (a == "--lines" or a == "--document") then
        if framing then usage("choose one input format") end
        framing = a
    elseif not positional and a ~= "-" and a:sub(1, 1) == "-" then
        usage("unknown option")
    elseif not command then
        command = a
    elseif not path then
        path = a
    else
        usage("expected one input")
    end
    i = i + 1
end

local commands = {encode=json.encode, decode=json.decode, validate=json.validate,
                  inspect=json.inspect, extract=json.extract}
local run = commands[command]
if not run then usage("expected a command") end
if literal and command ~= "encode" then usage("--literal-tags requires encode") end
if pointer and command ~= "extract" then usage("--pointer requires extract") end
path = path or "-"
local lines = framing == "--lines" or
    (not framing and (path:match("%.jsonl$") or path:match("%.ndjson$")))
if lines and command == "extract" then
    usage("extract requires one document, lines selected by " .. (framing or "filename"))
end

local input = io.stdin
if path ~= "-" then
    input = io.open(path, "rb")
    if not input then fail("cannot open input") end
end

local function convert(record, number)
    local ok, result = pcall(run, record, pointer or literal)
    if not ok then
        local where = number and ("record " .. number .. " (" .. (framing or "filename") .. "): ") or ""
        fail(where .. result)
    end
    if command == "validate" then return end
    if command == "inspect" then
        result = string.format('{"text":%d,"bytewise":%d,"textual":%d}',
            result.text, result.bytewise, result.textual)
    end
    write(result)
    if lines or command == "inspect" then write("\n") end
    if lines then flush() end
end

if lines then
    local number = 0
    while true do
        local line, err = input:read("*l")
        if err then fail("input read failed") end
        if not line then break end
        number = number + 1
        convert(line, number)
    end
else
    local source = input:read("*a")
    if not source then fail("input read failed") end
    convert(source)
end
if input ~= io.stdin and not input:close() then fail("input close failed") end
flush()
