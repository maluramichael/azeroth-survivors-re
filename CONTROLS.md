# Controls

**Azeroth Survivors** — top-down, one hand on WASD, the other on the wheel.

| When | Key / Input | Action |
|---|---|---|
| Menu | Click a race, gender, class and zone | make your pick (**Randomize** rolls one) |
| Menu | **Enter** (or **Enter World**) | start the run; the world travels to the zone picked |
| Playing | **W / S** or **up / down arrow** | run forward / backpedal, relative to the camera |
| Playing | **A / D** | strafe left / right |
| Playing | **left / right arrow** | turn the camera |
| Playing | **Space** | jump |
| Playing | **F** (from level 5) | your class's movement spell: Blink, Charge… aim at the cursor |
| Playing | **V** | enemy health bars on / off |
| Playing | **C** | character window: stats, abilities and talents |
| Playing | **Tab** (or click the icon at the bottom right) | cycle the focus the abilities pick targets by: nearest, lowest health, strongest |
| Playing | **left click** on an enemy | target it: its frame shows beside yours, and the abilities hit it first while it is in range (a click on bare ground clears it; a drag still turns the camera) |
| Playing | (no key) | the quest tracker under the minimap lists the run's three quests: slay, gather the items a creature drops (walk over them), survive |
| Level up | (no key) | an ability at rank 8 with its matching talent at rank 3 offers an **Evolution** card; found recipes are kept in the spellbook shown at the bottom |
| Any | **G** | toggle the picture polish (`?grade=0` starts it off) |
| Any | **Alt+Enter** | switch between windowed and fullscreen; kept across restarts |
| Playing | **T** | shoulder view, low behind the hero with the horizon in sight; T again goes back to the view you left |
| Playing | **mouse wheel** | zoom, from over the shoulder out to 70 yd |
| Playing | **drag** (either mouse button) | swing and tilt the camera |
| Playing | **Esc** | pause |
| Any | **gamepad** | left stick runs and strafes (the farther it leans, the faster), right stick turns the camera, **A** jumps / starts a run / goes back from the results, **B** the movement spell, **Start** pause, **Select** character window, **R3** shoulder view, D-pad left / up / right / down picks level-up card 1 / 2 / 3 / 4, **X** reroll, **Y** skip, **L1 / R1 / L2** the world buffs 8 / 9 / 0. On the pick screen the D-pad steps the class (left / right) and the zone (up / down); race and gender still take the mouse |
| Playing | — | abilities cast themselves (no aim) |
| Level up | **1 / 2 / 3** (or click a card) | pick an upgrade |
| Playing | **8 / 9 / 0** (or click a row) | take one of the three world buffs offered under the clock, at the start and every ten minutes; the first is taken after 15 s; the run does not pause |
| Menu | **Talents** button (under the zone list) | spend the character's talent points (one per level from 10), click a talent to add a rank; **Respec** gives them all back for free |
| Talents | **Esc** (or **Close**) | close the talents |
| Menu | **Normal / Heroic / Hardcore** (under the zone list) | enemy toughness and reward multiplier; Hardcore also drops no health gems; kept across runs |
| Paused | **Esc** | resume |
| Menu / Paused | **Options** button | sound volumes (drag a slider), mute, camera, windowed or fullscreen, Hold mouse (keep the cursor in the window while playing) and UI scale (Fit or Integer); kept across restarts |
| Options | **Esc** (or **Close**) | close the options |
| Menu / Playing / Paused | **F10** | open the options from anywhere; in a run it pauses, and closing goes back into the run. The key is set on the Controls tab or with `--menu-key 1..11` |
| Game over | **Enter** (or **Play again**) | back to the menu |
| Any | minimap **+ / −** / minimize | minimap zoom / collapse |
| Any | **F12** | screenshot, into the `--shots` folder or `Screenshots` in the state folder |
| Debug (`--debug`) | **F5** | hold the waves and the run clock / let them run again |
| Debug | **F6** | clear the field: every enemy dies, without loot |
| Debug | **F7** | god mode on / off (on at the start) |
| Debug | **F8** | the overlay (spawn rings, position, keys) on / off |
| Debug | **F9** | jump to the edge of the battleground the camera looks at |

The camera follows the hero and the hero faces where it looks; a drag with either mouse button
or the left and right arrows turn it, so one hand runs and strafes on WASD while the other turns. In
the menu it slowly orbits the preview hero; a left drag turns it and the wheel zooms. Your race, gender, class and zone are remembered across reloads.
