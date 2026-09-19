$ErrorActionPreference = "Stop"

script\loom\check_build_helpers.ps1
cargo check -p warp --locked
