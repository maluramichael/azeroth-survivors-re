@AGENTS.md

# This fork (maluramichael/azeroth-survivors-re)

`AGENTS.md` is upstream's file and stays untouched; the fork's own rules live here.

## Where the work happens

- This repository is a fork of OutThisLife/azeroth-survivors-re (`upstream`), not the original.
- All work happens on `features`, the fork's default branch, in the main tree
  `~/development/projects/azeroth-survivors-re`. It is what people see on the fork and what gets
  played locally. Commit straight on `features`; there are no feature branches and no pull
  requests to upstream. Do not ask about them.
- New upstream commits may be merged into `features` when Michael asks for it.

## Feature rounds with several agents in one tree

Bigger game features are built by several agents at once in the main tree. One tree means one
`target/` and one incremental build. A round runs like this:

1. The orchestrator (the main session) lays the shared groundwork itself first: data types,
   resources and the hooks every feature needs, plus an empty module per feature already
   registered in `crates/survivors-app/src/lib.rs` (`pub(super) fn plugin(app: &mut App)`). Commit it.
2. Cheap implementer agents (Sonnet) run in parallel, one feature each, in the background. Each
   brief lists exactly which files or functions the agent owns; agents edit only those (Edit,
   never a whole-file rewrite of a shared file), never touch `lib.rs`, run no git command that
   changes state, never launch the game, and check with
   `CC=gcc cargo check -p survivors-app --profile play`, ignoring errors in files they do not own.
3. The orchestrator then builds once (`cargo survivors`), fixes what breaks between features,
   runs the game (auto mode with `WOW_SURVIVORS_SHOTS`) and looks at the screenshots, reads the
   diffs, sends targeted follow-ups to the agents, and commits one commit per feature with its
   README row.

## Testing without anyone at the keyboard

- `cargo survivors -- --debug --class <c> --zone <z> -w --shots <dir> --script "6 shot a; 7 key F9;
  9 hold W 2; 12 shot b; 13 quit"` plays keys and saves screenshots from inside the game and then
  quits; no desktop capture needed (`crates/survivors-app/src/shots.rs`).
- `cargo survivors-sim` plays every class headless through whole runs for balancing
  (`crates/survivors-app/src/balance.rs`, knobs `SIM_*`). `the_run_keeps_its_rhythm` in the
  suite checks the run's timeline; run `cargo test -p survivors-app --profile play` after a
  gameplay change.

## Every new feature gets a screenshot and a README row

- Take a screenshot that shows the feature. `WOW_SURVIVORS_AUTO=<class>[:idle|:all|:late]`,
  `WOW_SURVIVORS_MAP=<zone>` and `WOW_SURVIVORS_SHOTS=<dir>` play a run by themselves and save
  screenshots without anyone at the keyboard (`crates/survivors-app/src/auto.rs`).
- Save it as JPEG, 1600 px wide, as `docs/screenshots/fork-<feature>.jpg`, and keep a copy in
  `~/.claude/screenshots/azeroth-survivors-re/`.
- Add a row at the top of the "What this fork adds" table in `README.md`: feature, what it does in
  one or two sentences, and the screenshot at `width="480"`. A change with nothing to show (a
  fix, tooling) gets a row without a screenshot.

## Playbook (gemeinsames Handbuch aller re-Projekte)

Gemeinsames Handbuch und Vorlagen für alle re-Projekte: `D:/development/projects/re/re-playbook` (`HANDBUCH.md`, `templates/`). Es ist die Quelle der Wahrheit für Renderer, Auflösung und Skalierung, Fenster und Alt+Enter, Maus, Launcher, Installer, CI, Icons, Hintergrundmodus, Tests, Orakel und Filme. Vor Arbeit an so einem Thema den Abschnitt lesen: `pwsh -File D:/development/projects/re/re-playbook/tools/handbuch.ps1 <Nummer oder Stichwort>` (ohne Argument die Abschnittsliste). Etwas Grundsätzliches, das besser gelöst ist als im Handbuch, als Datei nach `D:/development/projects/re/re-playbook/.inbox/` legen (`<JJJJMMTT-HHMM>-<projekt>-<thema>.md`: was, wo gebaut mit Commit, warum, offen). Die Session `private-re-playbook` ordnet es ein und meldet Widersprüche.

## graphify

This project has a knowledge graph at graphify-out/ with god nodes, community structure, and cross-file relationships.

Rules:
- For codebase questions, first run `graphify query "<question>"` when graphify-out/graph.json exists. Use `graphify path "<A>" "<B>"` for relationships and `graphify explain "<concept>"` for focused concepts. These return a scoped subgraph, usually much smaller than GRAPH_REPORT.md or raw grep output.
- If graphify-out/wiki/index.md exists, use it for broad navigation instead of raw source browsing.
- Read graphify-out/GRAPH_REPORT.md only for broad architecture review or when query/path/explain do not surface enough context.
- After modifying code, run `graphify update .` to keep the graph current (AST-only, no API cost).
