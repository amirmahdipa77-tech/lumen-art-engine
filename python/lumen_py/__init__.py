"""lumen_py — pure-Python (numpy + Pillow) reference renderer for Lumen scenes. By AmPa Studio, MIT."""
__version__ = "0.2.0"
from .render import render_scene, load_preset, list_presets, to_image, inspect  # noqa: F401
