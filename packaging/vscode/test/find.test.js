"use strict";

const test = require("node:test");
const assert = require("node:assert");
const { candidates, findVerilume, target, humanSize } = require("../find");

test("Windows: the installer first, then Scoop, Cargo and PATH", () => {
  const env = {
    LOCALAPPDATA: "profile\\AppData\\Local",
    ProgramFiles: "apps",
    PATH: "tools;apps\\Verilume",
  };
  const list = candidates("win32", env, "profile");
  assert.deepStrictEqual(list, [
    "profile\\AppData\\Local\\Programs\\Verilume\\verilume.exe",
    "apps\\Verilume\\verilume.exe",
    "profile\\scoop\\apps\\verilume\\current\\verilume.exe",
    "profile\\.cargo\\bin\\verilume.exe",
    "tools\\verilume.exe",
  ]);
});

test("macOS: the app, Homebrew, Cargo and PATH", () => {
  const list = candidates("darwin", { PATH: "bin:/usr/bin" }, "profile");
  assert.strictEqual(list[0], "/Applications/Verilume.app/Contents/MacOS/verilume");
  assert.ok(list.includes("/opt/homebrew/bin/verilume"));
  assert.ok(list.includes("profile/.cargo/bin/verilume"));
  assert.ok(list.includes("/usr/bin/verilume"));
  assert.ok(list.includes("bin/verilume"));
  assert.strictEqual(new Set(list).size, list.length);
});

test("Linux: the .deb and AUR place first", () => {
  const list = candidates("linux", { PATH: "bin", HOMEBREW_PREFIX: "brew" }, "profile");
  assert.strictEqual(list[0], "/usr/bin/verilume");
  assert.ok(list.includes("profile/.local/bin/verilume"));
  assert.ok(list.includes("bin/verilume"));
  assert.ok(list.includes("brew/bin/verilume"));
});

test("finds the first that exists", () => {
  const env = { PATH: "a:b" };
  assert.strictEqual(
    findVerilume("linux", env, "profile", (p) => p === "b/verilume"),
    "b/verilume"
  );
  assert.strictEqual(findVerilume("linux", env, "profile", () => false), null);
});

test("FILE:LINE and sizes", () => {
  assert.strictEqual(target("logs\\app.log", 42), "logs\\app.log:42");
  assert.strictEqual(target("/var/log/syslog"), "/var/log/syslog");
  assert.strictEqual(humanSize(3 * 2 ** 30 + 2 ** 29), "3.5 GB");
  assert.strictEqual(humanSize(320 * 2 ** 20), "320 MB");
});
