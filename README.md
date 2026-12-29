<p align="center"><img src="docs/icon.svg" width="76" alt=""></p>

<h1 align="center">Normalwright</h1>

<p align="center">Finds the normal maps in your game that are the wrong way round, and writes corrected copies.<br>Free, open source, one program. It never changes your files.</p>

<p align="center"><a href="#get-it">Get it</a> · <a href="#what-it-does">What it does</a> · <a href="#without-the-window">Without the window</a> · <a href="#how-it-can-tell">How it can tell</a> · <a href="#how-often-it-is-right">How often it is right</a> · <a href="#what-it-cannot-do">What it cannot do</a></p>

<p align="center">
<img src="docs/window.png" width="860" alt="A list of 14 normal maps, five of them marked as wrong. Below, the chosen map of a riveted metal plate three times: as a picture, lit as it is, and lit with green turned around. On the right the reasons."><br>
<sub>The real program with its example. This file is called "gl", but its pixels are DirectX.</sub>
</p>

There are two kinds of normal maps. In OpenGL maps green points up, in DirectX maps it points down. Godot, Unity, Blender and glTF use the first kind, Unreal the second. Mix them up and every bump is lit like a dent. It is easy to miss, and the file name often says nothing or something wrong.

Drop your project folder on Normalwright. It looks at the pixels of every normal map and says which kind it is, how sure that is, and when nobody can say it.

## What it does

- **Finds the maps:** by the material of a glTF model, the import files of Godot and Unity, the file name, and at last by the pixels.
- **Says which kind each one is,** with a score, and compares that with the file name and with what your engine needs.
- **Finds other mistakes:** a height map used as a normal map, a map saved through a colour curve, vectors of the wrong length, red and blue swapped, a seam in a picture that should repeat, too few steps, visible compression blocks.
- **Shows it:** the map as it is and with green turned around, side by side, on a tile or a ball. Drag the light and see for yourself.
- **Writes corrected copies** into another folder, after showing you the list. Your originals stay as they are, and a file that is there already is never written over.

| | |
| --- | --- |
| ![The evidence for a brick wall as orange squares, and the wall on two lit balls](docs/evidence.png) | ![The list of five files that will be written, with what happens to each](docs/copies.png) |
| **The evidence.** Every square of the map says OpenGL (blue) or DirectX (orange). | **Before anything is written** you see every file, its new name and why. |

It reads PNG and TIFF with 8 or 16 bits, JPG, TGA, BMP and WebP, and the pictures in `.gltf` and `.glb` files.

**What the copies are:** a PNG stays a PNG and a TGA stays a TGA. Only green changes. Size, bit depth, alpha and all other data in the file stay the same. Turn a copy around again and you have exactly the first pixels. A JPG becomes a PNG with the same pixels, because every new JPG would lose a little. Camera data and colour profiles of a JPG are not carried over. In a `.glb` only the wrong map is replaced.

## Get it

**Windows:** download [normalwright-windows-x64.zip](https://github.com/diellirexhaj/normalwright/releases/latest/download/normalwright-windows-x64.zip), unpack it and start `normalwright.exe`. Nothing gets installed. `nwright.exe` for the terminal is in it too. The files are not signed, so Windows may show "Windows protected your PC". Choose *More info*, then *Run anyway*.

**Or build it** with [Rust](https://rustup.rs) 1.95 or newer:

```
git clone https://github.com/diellirexhaj/normalwright
cd normalwright
cargo run --release
```

Then press *Try the example*, or drop a folder, pictures or models on the window. It needs a graphics card with OpenGL.

## Without the window

`nwright` does the same in a terminal:

```
cargo install --path crates/cli

nwright check my-game                          # what is wrong
nwright check my-game --all                    # every map with its score
nwright check my-game --target directx         # for Unreal
nwright fix my-game --out fixed --dry-run      # what would be written
nwright fix my-game --out fixed                # writes the copies
nwright example harbour                        # a made-up project to try it with
```

```console
$ nwright check harbour
Needed: OpenGL (a suggestion: project.godot belongs to Godot, which uses OpenGL. Change it with --target)

houses/bricks_nor_dx.png
          DirectX, score -0.95, 100 % of the tiles agree
  error   wrong-convention: is DirectX, needed is OpenGL

houses/plaster_normal.png
          not a normal map of this kind
  warning not-a-normal-map: it is grey, like a height, bump or roughness map

ship/hull_rivets_normal_gl.png
          DirectX, score -0.98, 100 % of the tiles agree
  error   wrong-convention: is DirectX, needed is OpenGL
  error   name-conflict: the name says OpenGL, the pixels are DirectX
...
14 maps: 7 right, 5 wrong, 1 where the pixels cannot say, 1 where it does not apply
```

`nwright rules` lists everything it can find. `--rule seam=off` switches one off, `--ignore "old/**"` leaves files out, `--json` prints JSON. In a pull request:

```yaml
- uses: actions/checkout@v4
  with:
    lfs: true
- run: cargo install --git https://github.com/diellirexhaj/normalwright normalwright-cli
- run: nwright check . --github
```

`--github` marks the files in the pull request.

| Exit code | |
| --: | --- |
| 0 | fine |
| 1 | `check` found a warning or an error (`--fail-on` changes that) |
| 2 | wrong use, a file that could not be read or written, or no normal map at all |

## How it can tell

A normal map holds the slope of a surface, once to the right (red) and once up (green). On a real surface the two belong together: how the sideways slope changes on the way up is the same as how the upward slope changes on the way to the right. When green is the wrong way round, one of the two has the opposite sign.

Normalwright cuts the map into squares, compares both numbers in each one at several sizes, and takes the average. **+1** is a perfect OpenGL map, **-1** a perfect DirectX map. Near 0 it says "not sure". The idea is not new, see [other tools](#other-tools).

**The pixels cannot say it when**

- the surface is flat or a pattern runs in one direction only, such as grooves, hair or corrugated metal. Both kinds look the same then.
- the map is very small, or its details are finer than its pixels.
- red *and* green are turned around. That reads like a right map, and the program will call it right.
- a bump was meant to be a dent. The program can say that a map fits together, not what somebody wanted.

**What your engine needs** is a suggestion from its project file. You can always change it. glTF models always need OpenGL. If Godot or Unity turns green around on import, that is taken into account. **In Unreal that setting is in binary files and is not checked.** The program says so when it sees an Unreal project.

## How often it is right

**Real textures:** 69 normal maps of 54 assets from [Poly Haven](https://polyhaven.com), whose file names say what they are (66 OpenGL, 3 DirectX).

| | Maps | Right | Wrong |
| --- | --: | --: | --: |
| Clear | 47 | 47 | 0 |
| Probably | 13 | 13 | 0 |
| Not sure | 9 | | |

These numbers look better than they are, for three reasons. I knew these maps when I chose the limits. They all come from one source. And only three are DirectX. Turning the others around would prove nothing, because that turns the score around exactly.

So here is a harder test: take half of the assets, set the limit for "not sure" only from them, and test on the other half. Over 2,000 random halves that gave **92 % right, 6 % not sure and 2 % wrong**. The limits in the program are stricter than the ones found that way.

**Made-up surfaces:** 13 patterns such as bricks, rock and scales, in 6 sizes, exact, with grain, as JPG down to quality 30, with baking errors and as islands of a model. Half of them are DirectX. These 4,056 were made with other random numbers than the ones I set the limits with, but the patterns are the same.

| | Maps | Right | Wrong | Not sure |
| --- | --: | --: | --: | --: |
| 128 pixels and larger | 2,704 | 2,467 | 0 | 237 |
| 32 and 64 pixels | 1,352 | 560 | 4 | 788 |

The four wrong ones are 64 pixels wide with grains of sand much finer than a pixel. Straight grooves are not in this table. They were "not sure" every time, as they should be. Below 128 pixels an answer is never called clear.

You can repeat it: `cargo run --release -p normalwright-engine --example sweep -- seed=900`, and with your own textures: `--example measure -- FOLDER`.

If it gets one of your maps wrong, please open an issue.

**Speed:** 140 maps of 2048 x 2048 take 5 to 8 seconds, 70 maps of 4096 x 4096 take 7 to 9 seconds and up to 1.8 GB of memory (Ryzen 5 5500, 6 cores, files already in the memory of Windows).

**Damaged files:** the tests cut and break thousands of files. The program has to answer with an error, never crash. Size and memory have limits.

### Not tested yet

- **Linux and macOS.** Nobody has started it there.
- **Import files of a real Unity project.** The program reads the text files that Unity writes, but the tests use files made by hand.
- **The windows for choosing files,** by hand. Files that are dropped on the program or named on the command line are tested.

## What it cannot do

- **Repair a map with both kinds in it.** It says so, but turning green around cannot fix that.
- **Read DDS, KTX, EXR, PSD** or the `.uasset` files of Unreal. DDS, KTX, EXR and PSD files that are named like normal maps are listed as not looked at.
- **Judge object space normal maps.** OpenGL and DirectX do not apply to them.
- **Fetch pictures from the web** that a glTF file names.
- **Point your engine to a new file name.** If the name changes, for example from `_dx` to `_gl`, you do that yourself. `--keep-names` keeps the old names.

## Other tools

- [Normal Map Workbench](https://normalmapworkbench.com/tools/flip-normal-map-green-channel) is a website that uses the same idea for one picture at a time.
- [NormalTextureProcessor](https://github.com/erich666/NormalTextureProcessor) checks folders for vectors of the wrong length and can convert between the kinds.
- If you know that all your maps are of one kind, your engine can turn them around on import, and ImageMagick can do it too: `magick in.png -channel G -negate out.png`.

## How it is built

| Crate | What is in it |
| --- | --- |
| `engine` | finding, reading, judging, writing. No window, no `unsafe` |
| `cli` | `nwright` |
| `ui` | the window, with [egui](https://github.com/emilk/egui) |
| `app` | `normalwright` |
| `sample` | the made-up surfaces for the example and the tests |

`cargo test --workspace` runs all tests. All pictures here are made by the program from its own example.

## License

MIT. The fonts are Inter, under the SIL Open Font License, and Hack, which comes with egui. The licences of all packages inside the programs are in [THIRD-PARTY.md](THIRD-PARTY.md). The names of engines and companies belong to their owners, who have nothing to do with this project.
