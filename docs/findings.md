# What we know about the game

Learned while making 1.1.0, in January 2027. "Seen" means logged in the running game.

## The table is loaded once

- **Seen:** the game loads `NpcThinkParam` at launch and keeps it until it closes. It was not replaced or reset in a run of
  8.5 minutes that went back to the title screen, nor in a run of 2 minutes in which the mod changed it once.
- **Seen:** the layout has version 9. There were 1178 rows, and `TeamAttackEffectivity` was not 0 in 616 of them.
- Version 1.0.0 repeated its change every second, because we believed that the title screen reloads the tables. It does not.

## What happens at launch

Times are in seconds after me3 loaded the DLL. They were about the same in all launches seen, all on one computer.

| Time | Seen |
|---|---|
| 0.3 | The game's table of steps is filled |
| 0.7 to 1.0 | The game has a window |
| 4.4 | `CSRegulationStep::STEP_Init` runs once, then `STEP_WaitLoadLocalFile` 3 to 5 times. There is no table yet |
| 4.5 | The table appears before the last call of `STEP_WaitLoadLocalFile`, but not in an earlier call of it |
| 4.5 | `STEP_Idle` runs, and the table is there. It runs in every frame from then on, also in missions |
| 6 | `TitleStep::STEP_BeginLogo` runs, and again when the game closes |
| At the end | `STEP_Finish` runs, and the table is gone |

- **Seen:** there is no earlier table that gets replaced. A change in the first call of `STEP_Idle` lasted until the game closed,
  in 4 of 4 launches.
- **Seen:** `CSRegulationManager` is an `FD4Singleton`, not an `FD4DerivedSingleton`.
- **Seen:** `TitleStep::STEP_BeginTitle` only runs if the logos are shown, at 10 s. me3 skips them by default, by giving
  `STEP_BeginLogo` the function of the step after it. So do not rely on these two. `CSRegulationStep` has nothing to do with
  that: the change in `STEP_Idle` came before the logos and lasted, both with and without them.

## What we tried

| Approach | Result |
|---|---|
| Change the table every second (1.0.0) | Works, but the repetition is not needed |
| Hook `STEP_Idle` for good (`51f62d7`) | Works, but has to look for a new table all the time, which never comes |
| Look for the table from the start (`cb09a3b`) | Failed in the game, see below |
| Wait for the window and 5 seconds, then change the table (`53216c7`) | Works, but 5 seconds is a guess |
| Hook `STEP_Idle`, change the table, and remove the hook (1.1.0) | The change lasts |

`cb09a3b` failed since it used `from_singleton::find::derived_singletons`, which only finds the other kind of singleton.
`from_singleton::map` finds both, but keeps the result of its first scan, so only call it once the game is set up.

## Hooking a step

- The game checks its code for changes (Arxan), according to [dearxan](https://github.com/tremwil/dearxan). Replacing a pointer
  in its data avoids that, and worked in the game.
- The game has tables of its steps in `.data`. An entry is a pointer to the function, then one to its name in UTF-16 in
  `.rdata`. [me3](https://github.com/garyttierney/me3) finds steps by name in the same way.
- **Seen:** the steps of `CSRegulationStep` are `STEP_Init`, `STEP_WaitLoadLocalFile`, `STEP_Idle`, `STEP_RequestDownload`,
  `STEP_WaitDownload`, `STEP_Applay` (sic), `STEP_Cancel` and `STEP_Finish`.
- Only hook names with `STEP_`. `THIS_CLASS` and `FD4STEPTEMPLATEBASE_CHILD_CLASS` look like entries, but what they point to
  does not seem to be a function.

## Reading memory is slow in Proton

In Proton 9 and 10, `ReadProcessMemory` asks another process even for the game's own memory. Wine 9 took about 0.4 ms for the 7
reads of one check, too much to do in every frame. Going by its source, Proton 11 reads directly. Writes always take the slow
way. The mod does its work on the game's thread, but only once, at launch.

## Finding out more

- Build with `cargo dll-dev` or `tools/package.sh dev`, and read `ac6-teamattack.log`. A later line that starts with `now` and
  has more than 0 rows means that the game loaded the table again.
- When the game closes, the last line can say that there is no `CSRegulationManager`, "so enemies still take turns". That is
  only the end of the game, not an error.
- The unit tests and a stand-in for the game in Wine cannot show when the game loads what. Changes to the start of the mod need
  a test in the game: a mission, back to the title screen, and another mission.
