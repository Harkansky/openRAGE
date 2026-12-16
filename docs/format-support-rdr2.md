# Red Dead Redemption 2: what works per format

State of the code, read from it; counts come from running the checks over a
full PC installation. **Nothing that OpenRAGE writes for RDR2 has been tried in
the running game yet.** "Works" below means: written, read back, compared.

- **Read**: OpenRAGE understands the content and shows it.
- **Edit**: content changed in OpenRAGE and written back.
- **Import**: content of a common file type (DDS, XML, OBJ, WAV …) taken in.
- **Create**: a new file of this format without one to start from.

Every edit goes into Lenny's Mod Loader's `lml/replace` folder and can be undone.
Any file can also be extracted and replaced as a whole, whatever its format (GUI
Import or drag and drop, `openrage extract` and `put`); resources must be `RSC8`
files. That is not repeated in the table.

| Format | Read | Edit | Import | Create | Open pull requests |
|---|---|---|---|---|---|
| Archives `.rpf` (RPF8) | yes: GUI, CLI | yes: replace, add and remove files, nested archives too (GUI, CLI) | – | no | [#266](https://github.com/Two-Play/openRAGE/pull/266): file name lists |
| Textures `.ytd` | yes: GUI, CLI | yes: any size and format of the game, add, remove (GUI; CLI `textures --set`, `--remove`) | DDS (GUI, CLI) | library only (`ytd_rdr2::create`) | – |
| Metadata as `PSO` (`.ymt`, `.ymf`) | yes, as XML: GUI, CLI | CLI only (`xml --set`) | XML (CLI) | no, its schema comes from the original | [#266](https://github.com/Two-Play/openRAGE/pull/266): more readable names |
| Metadata as resource (`.ymap`, `.ytyp`, some `.ymt`) | yes, as XML: GUI, CLI; maps also in 3D | no | no | no | #266: more readable names |
| Text and XML files (`.meta`, `.xml`, `.dat` …) | yes: GUI | yes: GUI editor | as whole file | as whole file | – |
| Text tables `.yldb` | yes: GUI, CLI (`rpf8 --text`) | no | no | no | – |
| Models `.ydr` | yes: GUI, CLI; export glTF | no | no | no | [#291](https://github.com/Two-Play/openRAGE/pull/291): new meshes from OBJ, CLI, written to a file (`--out`) |
| Models `.yft`, `.ydd`, ped outfits | yes: GUI, CLI; export glTF | no | no | no | – |
| Textures inside models | shown on the model | no | no | no | – |
| Collisions `.ybn` | no | no | no | no | [#292](https://github.com/Two-Play/openRAGE/pull/292) (draft): reading |
| Animations `.ycd` | yes: GUI, CLI; some motion approximated | no | no | no | – |
| Facial expressions `.yed` | used for peds | no | no | no | – |
| Audio `.awc` | yes: GUI, CLI; export WAV | no | no | no | – |
| Particles `.ypt` | no (refused: resource version 81) | no | no | no | – |
| Videos `.bk2` | yes: GUI, CLI | no | no | no | – |
| Scripts `.ysc`, navigation, vehicle records and the rest | as files only | no | no | no | – |

## Texture dictionaries

Details of the layout are in the module documentation of
`crates/rage-formats/src/texture/ytd_rdr2.rs`. A same-shape replacement only
overwrites pixels; everything else writes the dictionary anew, laid out like the
game's own.

Refused with a message: pixel formats no texture of the game has, block-compressed
textures whose sides are not multiples of 4, cube maps without six sides, volume
textures with mip levels, two names the game cannot tell apart, dictionaries with
unreadable textures, and the few in GTA V's older layout.

Check it on your own game (in memory only, nothing is written):

```bash
openrage rpf8 "<game folder>" --textures --rebuild
```

Measured: 88,377 dictionaries with 417,028 textures. Each was written with its own
pixels (same bytes), with changed pixels, anew (same textures, same fields besides
addresses) and with one texture added, one removed and one given another size and
format; each read back as written. One dictionary in GTA V's layout was left out.

Up to 0.9.0 some textures came out skewed, and were written skewed, mainly those with sides
that are no multiple of 32 pixels (972×540 interface pictures), the smallest mip levels
of uncompressed textures, and some arrays.

## PSO metadata

`openrage xml <path> --out file.xml`, edit the file, then
`openrage xml <path> --set file.xml`. Fields and types come from the original
file; XML that does not fit them is refused, and so are files OpenRAGE can read
only in part.

```bash
openrage rpf8 "<game folder>" --meta --rebuild
```

Measured: 69,246 PSO files. 52,656 come out byte for byte the same, 16,588 with other bytes
but the same XML, and 2 are readable only in part, so they are refused. In each of the
69,244 a changed number (where there is one) reads back as written.

## Page counts of a resource

Worked out for the dictionaries, and the same in all 97,387 resources measured
(every `.ytd`, and every resource of `data_0.rpf`). The block that the second
pointer of a resource's root (`0x08`) leads to holds the number of system pages in
byte 8 and of graphics pages in byte 9. A segment of 0 bytes has 0 pages, one
smaller than 64 KB has 1; any other has 1, plus 1 if its size is no multiple of
64 KB. Any writer that changes the size of a segment (as #291 does) has to set them.

## What is missing, by value for modding

1. Resource metadata (`.ymap`, `.ytyp`, some `.ymt`): XML back into the file.
2. Saving PSO metadata from the GUI's XML window.
3. Text tables `.yldb`.
4. Audio `.awc`.
5. Textures inside models, then new meshes for `.yft` and `.ydd` after #291.
6. Animations `.ycd`.
7. Reading particles `.ypt` at all.
