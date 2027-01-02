# 2-combat-frame: the frame of combat (AI33)

Work in progress. The types below are what other slices of combat build on.

| Type | What | Who fills or uses it |
|---|---|---|
| `f4_ai::combat::controller::Fighter` | One fighter: target, stances, and the parts that have a say | All |
| `controller::Parts` | The trait through which a fighter calls weapons, trees, areas, selectors, aims, views and their body | 34 to 39, 45 |
| `controller::{AimKey, ViewKey, AreaKey, SelectorKey, PathKey, ClusterKey, RequestKey, KeptKey}`, `board::{CoverKey, SuppressionKey}` | Keys for the arenas of those slices | 35, 37, 38, 42, 43, 50 |
| `controller::Choice` | Which of several wishes counts | 37, 38 |
| `controller::{Fights, Group, GroupId}` | All groups, and what they need of one | 35 |
| `controller::{Thing, Things, Saved, Loaded, Class}` | Things that saves write once and then name by number | All that save |
| `board::{Board, Key, keys}` | What somebody, a group or everybody keeps in mind | All |
| `events::{Event, EventKind, Listeners, Listener}` | What happened, and who hears of it | All |
| `state::State` | How the fight goes: sight of the target, courage, reach, dangers | All |
| `controller::{Line, LineSettings, Boards}` | What is said, and how long it is quiet after that | All |
