# Homebrew tap for Verilume

[Verilume](https://github.com/guangzhuwu/Verilume) opens, searches and edits text and log files of
any size (1–50+ GB) without freezing.

## Install

The command-line build, for macOS and Linux (`verilume` opens the window, `verilume-cli` is for
scripts):

```
brew install guangzhuwu/tap/verilume
```

The app for the Applications folder (macOS):

```
brew install --cask guangzhuwu/tap/verilume-app
```

The app is not signed, so macOS may refuse to open it the first time; the cask's notes show the
command that lets it run. The command-line build opens without asking. Both put `verilume-cli` on
the PATH, so install one of them.

## Update

```
brew upgrade verilume          # or: brew upgrade --cask verilume-app
```

A workflow brings the formula and the cask to each new Verilume release within six hours.
