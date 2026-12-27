# Offline flag atlas

SPDX-License-Identifier: GPL-3.0-only

The atlas artwork and its generator are original geometric drawings for Vaelis.
No third-party artwork or font data is included. Small emblems are simplified for
legibility at 20 × 14 logical points.

The 264 × 128 RGB PNG packs 40 × 28 pixel tiles in a six-column grid.
Each tile has two extruded edge pixels on every side. The final occupied slot
contains the neutral globe. Run `python rust-ui/assets/flags/generate.py` with
Pillow installed to regenerate the PNG. The generator is only used during asset
authoring. Rust embeds the resulting PNG at build time.
