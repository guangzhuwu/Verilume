// Where Verilume is installed, and how to hand it a file. No VS Code API here, so it can be
// tested with `node --test`.
"use strict";

const fs = require("fs");
const path = require("path");

function linuxbrewPrefix() {
  try {
    for (const line of fs.readFileSync("/etc/passwd", "utf8").split("\n")) {
      const home = line.split(":")[5];
      if (!home) continue;
      const prefix = path.posix.join(home, ".linuxbrew");
      if (fs.existsSync(path.posix.join(prefix, "bin", "brew"))) return prefix;
    }
  } catch {
    // No account database to read: PATH and HOMEBREW_PREFIX still cover the install.
  }
  return null;
}

/** The places Verilume's installers and package managers put it, most likely first. */
function candidates(platform, env, home) {
  const p = platform === "win32" ? path.win32 : path.posix;
  const exe = platform === "win32" ? "verilume.exe" : "verilume";
  const list = [];
  if (platform === "win32") {
    // The installer: per user, or for all users.
    if (env.LOCALAPPDATA) list.push(p.join(env.LOCALAPPDATA, "Programs", "Verilume", exe));
    for (const pf of [env.ProgramFiles, env.ProgramW6432]) {
      if (pf) list.push(p.join(pf, "Verilume", exe));
    }
    if (env.SCOOP) list.push(p.join(env.SCOOP, "apps", "verilume", "current", exe));
    if (home) list.push(p.join(home, "scoop", "apps", "verilume", "current", exe));
  } else if (platform === "darwin") {
    list.push("/Applications/Verilume.app/Contents/MacOS/verilume");
    if (home) list.push(p.join(home, "Applications", "Verilume.app", "Contents", "MacOS", "verilume"));
    list.push("/opt/homebrew/bin/verilume", "/usr/local/bin/verilume");
  } else {
    list.push("/usr/bin/verilume", "/usr/local/bin/verilume");
    if (home) list.push(p.join(home, ".local", "bin", "verilume"));
    const brew = env.HOMEBREW_PREFIX || linuxbrewPrefix();
    if (brew) list.push(p.join(brew, "bin", "verilume"));
  }
  if (home) list.push(p.join(home, ".cargo", "bin", exe));
  const pathVar = env.PATH || env.Path || "";
  for (const dir of pathVar.split(platform === "win32" ? ";" : ":")) {
    if (dir) list.push(p.join(dir, exe));
  }
  return [...new Set(list)];
}

/** The first candidate that exists, or null. */
function findVerilume(platform, env, home, exists) {
  return candidates(platform, env, home).find((c) => exists(c)) || null;
}

/** The argument that opens `file` (at 1-based `line` when given): Verilume reads FILE:LINE. */
function target(file, line) {
  return line ? `${file}:${line}` : file;
}

/** "1.5 GB" or "320 MB". */
function humanSize(bytes) {
  const gb = bytes / 2 ** 30;
  return gb >= 1 ? `${gb.toFixed(1)} GB` : `${Math.round(bytes / 2 ** 20)} MB`;
}

module.exports = { candidates, findVerilume, target, humanSize };
