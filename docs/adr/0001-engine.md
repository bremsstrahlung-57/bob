# Keep the engine independent of GPUI

Accepted for M0. Preserve the bob binary and its arguments. Move data, filtering, enumeration and operations into Rust libraries without GPUI. Keep window callbacks and image conversion at the edge. This allows measurement without a renderer and preserves the option to replace the UI. Defer empty crates until they have behavior to own.
