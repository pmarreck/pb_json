const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});
    const yyjson = b.dependency("yyjson", .{ .target = target, .optimize = optimize });
    const pb = b.dependency("printable_binary", .{ .target = target, .optimize = optimize });
    const wasm = target.result.cpu.arch == .wasm32;
    const adapter = b.addLibrary(.{
        .name = "pb_json",
        .linkage = if (wasm) .static else .dynamic,
        .root_module = b.createModule(.{
            .root_source_file = b.path("src/ffi.zig"),
            .target = target,
            .optimize = optimize,
            .link_libc = true,
        }),
    });
    adapter.root_module.addIncludePath(b.path("src"));
    adapter.root_module.addImport("printable_binary", pb.module("printable_binary"));
    adapter.installHeader(b.path("src/pb_json.h"), "pb_json.h");
    adapter.root_module.addCSourceFile(.{ .file = b.path("src/adapter.c"), .flags = &.{ "-Wall", "-Werror" } });
    adapter.root_module.linkLibrary(yyjson.artifact("yyjson"));
    b.installArtifact(adapter);
    if (wasm) {
        b.installArtifact(yyjson.artifact("yyjson"));
        return;
    }

    const consumer = b.addExecutable(.{
        .name = "test-consumer",
        .root_module = b.createModule(.{
            .root_source_file = b.path("tests/consumer.zig"),
            .target = target,
            .optimize = optimize,
            .link_libc = true,
        }),
    });
    consumer.root_module.addCSourceFile(.{ .file = b.path("tests/consumer.c") });
    consumer.root_module.linkLibrary(yyjson.artifact("yyjson"));
    b.installArtifact(consumer);
}
