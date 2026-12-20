# Uiua Native Compiler

This project is a second-edition version of https://github.com/Omnikar/uiua-analysis, rebuilt from the ground-up with more planning and design work than previously, and intending to target C instead of MLIR.

This project is an active work-in-progress. More details will be added as the project progresses.

## Installation

In your clone of this repository, run
```
cargo install --path .
```

## Language Server

The language server can be run with
```
uiuac lsp
```
The graph view can be opened via the `open-graph-view` workspace command, or can be set to open automatically with the `--open-graph` CLI flag.
