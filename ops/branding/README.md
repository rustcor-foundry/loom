# Loom Branding Helper

This directory owns the repeatable Loom branding pass that runs after upstream
syncs. The goal is to keep product-facing names, copy, and assets consistent
without hand-editing the same Warp-facing text every time upstream moves.

## Files

- `transforms.toml` is the source of truth for idempotent branding rules.
- `assets/` stores canonical Loom artwork used by asset-swap rules.
- `apply_loom_branding.ps1` applies or previews the rules.

## Usage

Preview changes:

```powershell
script\apply-loom-branding.ps1 -DryRun
```

Apply changes:

```powershell
script\apply-loom-branding.ps1
```

Preview a temporary reverse pass for cleaner upstream diff review:

```powershell
script\apply-loom-branding.ps1 -Reverse -DryRun
```

## Rule Types

- `file_replace`: literal replacement in a single file.
- `regex_replace`: regex replacement across a glob.
- `asset_swap`: copy a canonical Loom asset into a target path.
- `preserve`: skip files or file/content pairs that intentionally retain
  inherited names, package identifiers, protocol names, or historical import
  context.

Rules must be safe to run repeatedly. If running the helper on an already
branded tree changes anything unexpected, tighten the rule or add a preserve
rule before committing.

