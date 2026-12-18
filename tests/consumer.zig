extern fn yyjson_version() u32;
extern fn check_numbers() c_int;

pub fn main() !void {
    if (yyjson_version() != 0x000D00) return error.WrongVersion;
    if (check_numbers() != 0) return error.RawNumbersChanged;
}
