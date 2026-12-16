# GTA IV: what OpenRAGE can do with each format

Taken from the code, with file counts of the Complete Edition (its `.img` and
`.rpf` archives).

**Nothing written by OpenRAGE has been tried in the running game unless the
last column says so.** "Measured" means: every file of the game was written
again and read back, and the result compared with the original.

- **Read**: OpenRAGE understands the contents, not only the bytes.
- **Edit**: values of an existing file can be changed.
- **Import**: contents come from a common format (PNG, DDS, OBJ, text).
- **Create**: a file can be made without one of the game as a template.

Whatever the format, any file can be taken out, replaced, renamed, added and
removed: in the window, or with `openrage put`, `rm`, `mv`. Changes go to the
update folder, or to the game's files with the originals kept; both can be
undone.

## Archives

| Format | Read | Edit | Create | Where | Measured |
|---|---|---|---|---|---|
| `.img` (IMG3) | ✅ | ✅ | – | window, `put`, `rm`, `mv` | all 254 tables rebuilt as the game has them (46,654 resources: type, flags, padding and the resource bit) |
| `.rpf` (RPF2, RPF3) | ✅ | ✅ | – | window, `put`, `rm`, `mv` | all 49 tables rebuilt byte for byte |

## Contents

| Format | Files | Read | Edit | Import | Create | Where | Measured |
|---|---|---|---|---|---|---|---|
| `.wdr` drawables | 22,603 | ✅ | ✅ meshes, textures inside | ✅ OBJ, PNG, DDS | – | look: window, `model`; textures: window; meshes: `replace-model` | 22,471 read back the same; 68 refused, 64 not compared (see below) |
| `.wdd` drawable dictionaries | 2,280 | ✅ | ✅ meshes of every drawable | ✅ OBJ | – | look: window, `model`; meshes: `replace-model` | with `.wft`: 23,085 drawables read back the same; 49 refused, 18 not compared |
| `.wft` fragments (vehicles, breakable objects) | 1,828 | ✅ | ✅ meshes of the body and of its pieces | ✅ OBJ | – | look: window, `model`; meshes: `replace-model` | see `.wdd` |
| `.wtd` texture dictionaries | 6,400 | ✅ | ✅ replace, add, remove | ✅ PNG, DDS | – | window, `textures` | 16,220 dictionaries with 136,125 textures (also those inside models) read back the same |
| `.wpl` placements | 1,151 | ✅ | ✅ as text | ✅ text | – | window, `text --import` | all 1,151 files (458,048 records) go to text and back byte for byte |
| `.gxt` texts | 19 | ✅ | ✅ as text | ✅ text | ✅ in code only | window; `text` only shows them | all 5,498 tables (671,627 texts) go to text and back unchanged |
| `.ide`, `.ipl`, `.dat`, `.cut` and other plain text | | ✅ | ✅ | ✅ | ✅ | window | plain text, nothing is converted |
| `.wbn`, `.wbd` collisions | 1,079 | ✅ | ❌ | ❌ | ❌ | look: window, `model` | |
| collisions inside `.wdr` and `.wft` | | – kept | ❌ | ❌ | ❌ | – | kept unchanged when meshes are replaced |
| `.wad` animations | 1,772 | ✅ | ❌ | ❌ | ❌ | window, `clips` | |
| `.wpfl` effect lists | 5 | ✅ | ❌ | ❌ | ❌ | `particles`, cutscenes | |
| `.sco` scripts | 941 | ✅ disassembly | ❌ | ❌ | ❌ | window, `script` | |
| sounds (`audio/*.rpf`) | 3,286 | ◐ heard in cutscenes only | ❌ | ❌ | ❌ | `cutscene` | |
| `.wnv` navigation meshes | 10,839 | ❌ | ❌ | ❌ | ❌ | – | |
| `.nod` path nodes | 192 | ❌ | ❌ | ❌ | ❌ | – | |
| `.wbs`, `.rrr`, `.rbs`, `.whm` | 5,956 | ❌ | ❌ | ❌ | ❌ | – | |

## Replacing a model

```
openrage replace-model pc/models/cdimages/vehicles.img/turismo.wft car.obj --mods
```

- The model keeps its shaders. OBJ materials go to them in order (`--shader`
  puts all on one); a material with a texture of its own gets a copy of its
  shader that shows it.
- What an OBJ file has no place for (vertex colours, bone weights, further
  texture coordinates) comes from the nearest vertex of the original.
- Parts named after a bone move with it, as in GTA V. In a `.wdd`, parts named
  after a drawable replace it.
- Textures of a `.wdr` are put into it. No `.wdd` or `.wft` of the game has
  textures inside; theirs go into the texture dictionary the model uses.
  Where several models share that dictionary, they all see the change.
- Every detail level gets the mesh; `--lod` gives further ones their own.

Measured (`openrage verify --models --rebuild`): every one of the 26,711 files
written anew with its own meshes. 45,556 drawables with 177,924 meshes read
back the same, 117 were refused (several pieces), 82 were not compared because
the game's own normals or texture coordinates are not numbers, 0 errors. With
the vertices in another order, as an import has them, 3.1 % of 81 million get
another colour, tangent or further texture coordinate than the original:
several vertices at one place cannot always be told apart.

Refused with a message, because it cannot be written yet:

- models of several rigid pieces that each sit on a bone of their own,
- more detail levels than the model has,
- vertex components of an unknown kind.

Not changed: collisions, skeletons, how a fragment breaks, and the "damaged"
models of breakable objects.

## What is missing, in order of value

1. Collisions (`.wbn`, `.wbd`, and those inside `.wdr` and `.wft`): a new
   model keeps the old one's collision.
2. Models of several rigid pieces, and the "damaged" models of fragments.
3. Animations (`.wad`).
4. Sounds: a player, then replacing them.
5. Effect lists (`.wpfl`).
6. `.gxt` on the command line (`text --import` takes only `.wpl`).
7. Navigation meshes and path nodes, not read yet.
8. Scripts (`.sco`): only worth it with an assembler whose output matches the
   game's files byte for byte.
