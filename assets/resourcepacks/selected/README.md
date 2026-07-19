Selected external texture pack
==============================

This folder is used by KoaVoxel as a drop-in block texture source.

The bundled downloader in the development workflow fetches selected block textures from Luanti/Minetest Game:

- Source: https://github.com/luanti-org/minetest_game
- Media license: CC BY-SA 3.0, as documented by that project.

These are not Mojang/Minecraft assets. They are used as an open-license voxel texture stand-in so the renderer can exercise real PNG resource-pack loading.

You can replace this folder with an extracted Minecraft-style resource pack you are legally allowed to use. KoaVoxel looks for paths such as:

- `assets/minecraft/textures/block/stone.png`
- `textures/block/stone.png`
- Minetest-style names such as `default_stone.png`
