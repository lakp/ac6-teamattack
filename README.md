# ac6-teamattack

Enemies in Armored Core VI: Fires of Rubicon no longer wait their turn to attack.

In the unmodded game, most enemies in a group hold their fire while a few of them attack. This mod sets that limit,
`TeamAttackEffectivity`, to 0 for every enemy, including those that other mods or patches add.

It is a DLL loaded by [me3](https://github.com/garyttierney/me3), for Windows or for Proton on Linux. It only changes the
running game: `regulation.bin` and your save stay as they are, and without the mod everything is as before.

## Installing

1. Install [me3](https://github.com/garyttierney/me3).
2. Unzip the mod anywhere and keep its files together.
3. Launch the profile from that folder:

   ```bash
   me3 launch -p ac6-teamattack.me3
   ```

To use it with other mods, add the DLL to your own profile:

```toml
[[natives]]
path = 'ac6_teamattack.dll'
```

The profile uses your normal save. me3 keeps the game offline unless a profile says otherwise.

## If something goes wrong

The mod writes `ac6-teamattack.log`, next to the DLL, only if there is an error. If there is no such file and enemies still
take turns, check that me3 loaded the DLL.

A patch of the game can change how its data is laid out. The mod then changes nothing, says so in the log, and needs an
update.

## For developers

Building needs a stable Rust toolchain and mingw-w64 (`gcc-mingw-w64-x86-64` on Debian and Ubuntu).

```bash
rustup target add x86_64-pc-windows-gnu
```

| Command | Does |
|---|---|
| `cargo test` | Tests what finds the values and the step to hook, on Linux |
| `cargo dll` | Builds the DLL |
| `tools/package.sh` | Builds the DLL and zips it for a release into `target/` |

The mod sets the byte at 0x54 of every row of `NpcThinkParam`, a table in the game's `CSRegulationManager`, to 0. The offset
belongs to version 9 of the table's layout, which the mod checks first.

The game drops its tables at the title screen and loads them again, so the mod hooks `CSRegulationStep::STEP_Idle`, the step
in which the game takes over new tables, as far as me3's code shows. It is not only for loading, so the hook checks up to ten
times a second whether the table is a new one, and only changes it then.

To hook the step, the mod finds it by name in the game's table of steps and replaces the pointer to its function. It changes
no code, as the game checks its code for changes.

## Credits

- Inspired by [No More Turn Taking on Nexus Mods](https://www.nexusmods.com/armoredcore6firesofrubicon/mods/269) by cbundy99
- How the param tables lie in memory was learned from
  [The Grand Archives' Cheat Engine table](https://github.com/The-Grand-Archives/ARMORED-CORE-VI-CT-TGA) (GPL-3.0).
- That the step exists, and how the tables of steps lie in memory, was learned from
  [me3](https://github.com/garyttierney/me3).
- The layout of `NpcThinkParam` was learned from [Paramdex](https://github.com/soulsmods/Paramdex) and
  [Smithbox](https://github.com/vawser/Smithbox).
