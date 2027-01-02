# What we know about the game

Learned while making 1.1.0, in January 2027. "Seen" means logged in the running game.

## The table is loaded once

- **Seen:** the game loads `NpcThinkParam` at launch and keeps it until it closes. It was not replaced or reset in a run of
  8.5 minutes that went back to the title screen, nor in a run of 2 minutes in which the mod changed it once.
- **Seen:** the layout has version 9. There were 1178 rows, and `TeamAttackEffectivity` was not 0 in 616 of them.
- Version 1.0.0 repeated its change every second, because we believed that the title screen reloads the tables. It does not.

## What happens at launch

Times are in seconds after me3 loaded the DLL, and differ between runs and computers.

| Time | Seen |
|---|---|
| 0.7 to 1.0 | The game has a window |
| 4.4 | `CSRegulationStep::STEP_Init` runs once, then `STEP_WaitLoadLocalFile` 4 times |
| 4.5 | `STEP_Idle` starts, and runs in every frame from then on, also in missions |
| 5.7 to 6.0 | First look at the table: it is there, and a change made at 6.0 lasts |
| At the end | `STEP_Finish` runs, and the table is gone |

So a window does not mean that the tables are loaded, which is why the mod waits 5 more seconds. No log
shows the table before 5.7 s, so we do not know in which step it appears, or whether an earlier one is replaced.

## What we tried

| Approach | Result |
|---|---|
| Change the table every second (1.0.0) | Works, but the repetition is not needed |
| Hook `STEP_Idle` | Works, but the step runs in every frame, so the hook had to look for a new table all the time |
| Start at once, without waiting for the window (`cb09a3b`) | Failed in the game, and was reverted |
| Wait for the window and 5 seconds, then change the table (1.1.0) | The log of the game shows that the change lasts |

The reason for the failure is not confirmed. That version differed in two ways, and with a stand-in for the game, each of them
alone made it fail:

- **It missed a kind of singleton.** The game has `FD4Singleton` and `FD4DerivedSingleton`. `from_singleton::map` finds both,
  `from_singleton::find::derived_singletons` only the latter. We do not know which kind `CSRegulationManager` is.
- **It was early.** It may have changed a table that the game then replaced.

`from_singleton::map` also keeps the result of its first scan, so calling it before the game is set up can make it miss
singletons for good.

## If a hook is ever needed

- The game checks its code for changes (Arxan), according to [dearxan](https://github.com/tremwil/dearxan). Replacing a pointer
  in its data avoids that, and worked in the game.
- The game has tables of its steps in `.data`. An entry is a pointer to the function, then one to its name in UTF-16 in
  `.rdata`. [me3](https://github.com/garyttierney/me3) finds steps by name in the same way.
- **Seen:** the steps of `CSRegulationStep` are `STEP_Init`, `STEP_WaitLoadLocalFile`, `STEP_Idle`, `STEP_RequestDownload`,
  `STEP_WaitDownload`, `STEP_Applay` (sic), `STEP_Cancel` and `STEP_Finish`.
- Only hook names with `STEP_`. `THIS_CLASS` and `FD4STEPTEMPLATEBASE_CHILD_CLASS` look like entries, but what they point to
  does not seem to be a function.
- Commit `51f62d7` has a working hook.

## Reading memory is slow in Proton

In Proton 9 and 10, `ReadProcessMemory` asks another process even for the game's own memory. Wine 9 took about 0.4 ms for the 7
reads of one check, too much to do in every frame. Going by its source, Proton 11 reads directly. Writes always take the slow
way. The mod reads from its own thread, so the game does not wait for it.

## Finding out more

- Build with `cargo dll-dev` or `tools/package.sh dev`, and read `ac6-teamattack.log`. A later line that starts with `now` and
  has more than 0 rows means that the game loaded the table again.
- When the game closes, the last line can say that there is no `CSRegulationManager`, "so enemies still take turns". That is
  only the end of the game, not an error.
- The unit tests and a stand-in for the game in Wine cannot show when the game loads what. Changes to the start of the mod need
  a test in the game: a mission, back to the title screen, and another mission.
