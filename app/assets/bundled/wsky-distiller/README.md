# Bundled WSKY Distiller tools

Loom can expose local web research tools to local models when these binaries are present:

- `distill` or `wsky-distill`
- `distill-render` or `wsky-render`

Package builds should place binaries in the platform directory under this folder:

```text
app/assets/bundled/wsky-distiller/
  windows-x64/distill.exe
  windows-x64/distill-render.exe
  macos-arm64/distill
  macos-arm64/distill-render
  linux-x64/distill
  linux-x64/distill-render
```

At runtime, Loom checks this bundled resource location before falling back to commands
installed on `PATH`. Developers can override the search directory with
`LOOM_WSKY_DISTILLER_DIR`.

Use `script/prepare_bundled_wsky_distiller.ps1` to clone
`rustcor-foundry/wsky-distiller`, build it, and copy the release binaries into the
correct platform folder.
