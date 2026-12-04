// Builds ghostty.c against libghostty-vt from ./ghostty-src (checkout of tag vt-1.0.2, not tracked).
const std = @import("std");
pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});
    const mod = b.createModule(.{ .target = target, .optimize = optimize, .link_libc = true });
    mod.addCSourceFiles(.{ .root = b.path("."), .files = &.{"ghostty.c"} });
    if (b.lazyDependency("ghostty", .{ .target = target, .optimize = optimize })) |dep| mod.linkLibrary(dep.artifact("ghostty-vt-static"));
    b.installArtifact(b.addExecutable(.{ .name = "ghostty", .root_module = mod }));
}
