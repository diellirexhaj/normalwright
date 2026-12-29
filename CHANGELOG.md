# Changelog

## Not released yet

- `nwright check --github` names the right files when the folder is reached through a link, as on macOS

## 0.1.0

First version.

- Finds normal maps in folders and glTF models: by material, engine import file, name and pixels
- Says from the pixels whether a map is OpenGL or DirectX, how sure that is, and when nobody can say
- Compares that with the file name and with what the engine needs (Godot, Unity, Unreal, glTF)
- Finds other mistakes: height maps, colour curves, wrong lengths, seams, few steps, compression blocks
- Writes corrected copies into another folder, also inside GLB and glTF, after showing what will be written
- A window with the map under a movable light, before and after, on a tile or a ball
- `nwright` does the same on the command line, with JSON and exit codes for CI
