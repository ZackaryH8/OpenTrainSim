# Standard formats used as they are

Status: draft
These follow public specifications. Only what is special here is listed.

| Extension | Format | Used for | Notes |
|---|---|---|---|
| `.tga` | Truevision TGA | terrain and source textures | types 2 (32 or 24-bit), 10 (RLE), 3 (8-bit grey) |
| `.dds` | DirectDraw Surface | `dev/` effect textures | uncompressed, DXT1 or DXT5 |
| `.png`, `.jpg`, `.gif`, `.bmp`, `.psd`, `.ico` | images | previews, HTML pages, splash | two `.png` files are really JPEG: check content, not extension |
| `.wav` | RIFF WAVE | rare audio | see [dav.md](dav.md) |
| `.ogv` | Ogg video | start-up video | |
| `.swf` | Flash (27 compressed `CWS`, 2 plain `FWS`) | menus, HUD, loading screens | run by an embedded Flash player |
| `.ttf`, `.otf` | fonts | interface | |
| `.cur`, `.ani` | Windows cursors | mouse pointers | |
| `.html` | HTML | scenario messages, route descriptions | with or without UTF-8 mark |
| `.json` | JSON | font mapping per language (`data/scaleform`), tool settings | |
| `.txt`, `.csv`, `.ini`, `.vdf`, `.xls`, `.pdf` | various | notes, star catalogue, installer, manuals | star catalogue belongs to the sky library |

## Not game data
`.exe`, `.dll`, `.dlu`, `.lib`, `.config`, `.metagen`, `.bat`, `.db` (Windows
thumbnails) are programs, build files or leftovers. Not specified.
