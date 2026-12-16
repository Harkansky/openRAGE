# GTA V: what each format can do

This is the state of the code for GTA V Legacy and Enhanced: what OpenRAGE
reads, what it can change, and where. It was checked in the code, not copied
from other documents; the numbers are measured on the files of both games.

**Nothing written here has been tried in the running game unless a line says
so.** "Written back" means: the file is read, written anew, read again, and
holds the same.

## Words

- **Read:** shown or exported.
- **Edit:** change a part of the file in OpenRAGE (a texture, a sound, a line of text).
- **Import:** build the file from another format (OBJ, openFormats, XML, WAV, DDS).
  The game file is always the template: what the other format does not carry stays.
- **Create:** make a file without a template.
- **GUI** is the explorer, **CLI** the `openrage` command. Every change goes into
  the `mods` folder (or where you chose) and can be undone.

## Matrix

✅ both games · ◐ with limits, see below · – no

| Format | Read | Edit | Import | Create | Where |
|---|---|---|---|---|---|
| Archives `.rpf` (RPF7, nested) | ✅ | ✅ | – | ✅ | GUI, CLI (`put`, `rm`, `mv`, `mkdir`, `archive`) |
| DLC packs, `.oiv` packages | ✅ | – | – | ✅ | GUI, CLI (`dlc`, `oiv`) |
| Textures `.ytd` | ✅ | ✅ | ✅ DDS, `.otd` | – | GUI, CLI (`textures --set/--remove`, `import-openformats`) |
| Textures inside `.ydr`, `.yft`, `.ydd` | ✅ | ✅ | ✅ DDS | – | GUI, CLI (`textures`) |
| Props `.ydr` | ✅ | textures | ✅ OBJ, `.odr` | – | GUI (openFormats; OBJ with the OBJ tools plugin), CLI (`replace-model`, `import-openformats`) |
| Vehicles and fragments `.yft` | ✅ | textures | ✅ OBJ, `.oft` | – | as `.ydr` |
| Clothing and dictionaries `.ydd` | ✅ | textures | ✅ OBJ, `.odd` | – | as `.ydr` |
| Collisions `.ybn`, and those in `.ydr` | ✅ | – | ◐ OBJ | – | CLI (`replace-model`, `--collision`) |
| Maps and types `.ymap`, `.ytyp`, `.ymt` (RSC meta) | ✅ XML | – | ✅ XML | – | reading GUI and CLI; import CLI (`import-xml`), `.oiv` packages |
| `.ymt`, `.ymf`, `.cut`, `.pso` (PSO) | ✅ XML | – | ✅ XML | – | as above |
| `.ymt` and others in RBF | ✅ XML | – | – | – | GUI, CLI |
| Text files (`.meta`, `.xml`, `.dat`, …) | ✅ | ✅ | – | ✅ | GUI editor, CLI (`put`) |
| Game text `.gxt2`, `.nametable` | ✅ | ✅ | – | – | GUI editor; reading also CLI (`text`) |
| Sounds `.awc` | ✅ | ✅ replace, add, delete | ✅ WAV, `.oac` | – | GUI; export CLI |
| Streamed audio `.awc` (music, radio, speech in cutscenes) | ✅ | – | – | – | GUI, CLI (`audio`) |
| Audio data `.rel` | ◐ fields of many types | – | – | – | GUI, CLI (`audio`) |
| Animations `.ycd` | ✅ | – | – | – | GUI, CLI (`clips`) |
| Paths `.ynd`, `.ynv`, vehicle records, waypoints `.yvr`, `.ywr` | ✅ | – | – | – | GUI |
| Particles `.ypt` | ◐ lists, textures, models | – | – | – | GUI, CLI (`particles`) |
| Expressions `.yed` | ◐ as used by animations | – | – | – | – |
| Scripts `.ysc` | ◐ code listing | – | – | – | GUI, CLI (`script`) |
| Scaleform `.gfx` | ◐ facts, as `.swf` | – | – | – | GUI, CLI (`media`) |
| Video `.bik` | ✅ | – | – | – | GUI, CLI (`media`) |
| Cloth `.yld`, frame filters `.yfd`, move networks `.mrf`, shaders `.fxc` | – | – | – | – | – |

Any file can also be replaced as a whole with one made by another program
(`openrage put`, or by dropping it on the explorer).

## Measured

<!-- MEASURED -->

Run it yourself (a path after the options checks one archive):

```sh
openrage verify --models --openformats   # models as text and back, then written back
openrage verify --collisions --rebuild
openrage verify --meta --rebuild         # metadata to XML and back
openrage verify --textures --rebuild
```

## Limits

**Models.** The shaders, the skeleton and the physics stay those of the game
file. A model needs a shader of the template for each of its materials; the
text formats can name other parameter values, but these are not taken over yet
(the import says so). In fragments the distances of the detail levels stay. A
`.ydd` takes the drawables named in the import, the others stay; no drawable can
be added. Meshes whose bones the skeleton does not have are refused.

**Collisions.** One mesh with at most 32,767 triangles. It replaces the whole
collision, boxes, spheres and capsules included.

**Metadata.** Only structures the original file describes can be used: a
`.ytyp` without interiors cannot get one. Use a file that has what you need as
the template. Fields left out of the XML become zero. A file holding something
its XML does not show is refused before anything is written. The encrypted list
the game's files carry at the end of their header is left out when the data
changes; CodeWalker's files do not have it either.

**Sounds.** Only containers of single sounds. Streamed ones are refused.

## What is missing, by value for modding

1. **Editing metadata in the explorer.** The writer is there, the explorer only shows the XML.
2. **Creating `.ymap` and `.ytyp`** from nothing, with structures of our own
   (needed to add entities or interiors to a file that describes none).
3. **Streamed audio** in `.awc` (radio, music).
4. **Animations `.ycd`.**
5. **Traffic and navigation** `.ynd`, `.ynv`: needed by every new road or interior.
6. **Shader parameters** from openFormats, and models with shaders the template lacks.
7. **Particles `.ypt`:** first the textures inside.
8. **Audio data `.rel`:** many types are still unknown fields.
9. `.yvr`, `.ywr`, RBF, `.yld`, `.yed`: small demand.
