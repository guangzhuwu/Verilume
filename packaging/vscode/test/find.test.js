"use strict";

const test = require("node:test");
const assert = require("node:assert");
const { candidates, findVerilume, target, humanSize } = require("../find");

test("Windows: the installer first, then Scoop, Cargo and PATH", () => {
  const env = { LOCALAPPDATA: "C:\\Users\\a\\AppData\\Local", ProgramFiles: "C:\\Program Files", PATH: "C:\\tools;C:\\Program Files\\Verilume" };
  const list = candidates("win32", env, "C:\\Users\\a");
  assert.deepStrictEqual(list, [
    "C:\\Users\\a\\AppData\\Local\\Programs\\Verilume\\verilume.exe",
    "C:\\Program Files\\Verilume\\verilume.exe",
    "C:\\Users\\a\\scoop\\apps\\verilume\\current\\verilume.exe",
    "C:\\Users\\a\\.cargo\\bin\\verilume.exe",
    "C:\\tools\\verilume.exe",
  ]);
});

test("macOS: the app, Homebrew, Cargo and PATH", () => {
  const list = candidates("darwin", { PATH: "/usr/bin:/opt/homebrew/bin" }, "/Users/a");
  assert.strictEqual(list[0], "/Applications/Verilume.app/Contents/MacOS/verilume");
  assert.ok(list.includes("/opt/homebrew/bin/verilume"));
  assert.ok(list.includes("/Users/a/.cargo/bin/verilume"));
  assert.ok(list.includes("/usr/bin/verilume"));
  assert.strictEqual(new Set(list).size, list.length);
});

test("Linux: the .deb and AUR place first", () => {
  const list = candidates("linux", { PATH: "/usr/bin:/home/a/bin" }, "/home/a");
  assert.strictEqual(list[0], "/usr/bin/verilume");
  assert.ok(list.includes("/home/a/.local/bin/verilume"));
  assert.ok(list.includes("/home/a/bin/verilume"));
});

test("finds the first that exists", () => {
  const env = { PATH: "/a:/b" };
  assert.strictEqual(findVerilume("linux", env, "/home/x", (p) => p === "/b/verilume"), "/b/verilume");
  assert.strictEqual(findVerilume("linux", env, "/home/x", () => false), null);
});

test("FILE:LINE and sizes", () => {
  assert.strictEqual(target("C:\\logs\\app.log", 42), "C:\\logs\\app.log:42");
  assert.strictEqual(target("/var/log/syslog"), "/var/log/syslog");
  assert.strictEqual(humanSize(3 * 2 ** 30 + 2 ** 29), "3.5 GB");
  assert.strictEqual(humanSize(320 * 2 ** 20), "320 MB");
});
