# Parameters of the engine

[README](../README.md) · [Plugins in Lua](script.md) · **Parameters** · [All functions](script-api.md) · [中文](zh-CN/parameters.md)

Written by the engine from the lists in its code. Each value here can be changed while a game runs. The table says where it comes from at first. What is measured or not compared yet may be different in the original, above all in modules with other settings than Native.

| Who | How |
|---|---|
| A module | In its `module.ini`, for those that come from there |
| A plugin | [`plugin.set_parameter("walk.brakes", true)`](script-api.md#plugin-set-parameter), for as long as the plugin runs |
| The player | In the file with the settings, under `engine`: `{ "engine": { "walk.brakes": true } }` |
| An AI | [`values`](ai-tools.md#values) with `{ "set": { "engine.walk.brakes": true } }` |

If several change the same one, the one farther down in this table counts. Of two plugins it is the one who did it last, and an AI counts as the player. [`plugin.parameters()`](script-api.md#plugin-parameters) lists them with their present values and tells who has changed them.

<a id="action"></a>
## `action`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `action.blend` | 0.1 | 0, 1 | fixed in the program of the original | The seconds that each step of `arf_blend_in_` takes, at the usual speed. A new action is mixed with the pose before it for that long. |

<a id="agent"></a>
## `agent`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `agent.dropped` | 180 | 1, 86400 | `mission_object_prune_time` in `module.ini` of the original | Seconds for which a weapon stays on the ground that somebody has dropped. |
| `agent.dropped_by_all` | 500 | 0, 4096 | `iMaxNumPrunableMissionObjects` in `rgl_config.ini` of the original | Things that people have dropped which lie in a scene at most. The oldest goes first. |
| `agent.falls` | 1 | 0, 1000 | `fall_damage_multiplier` in `module.ini` of the original | The damage of a fall, as a factor. |
| `agent.jumps` | 4.5 | 0, 100 | fixed in the program of the original | Metres a second upwards with which a jump begins. |
| `agent.jumps_again` | 2 | 0, 60 | `fJumpCooldown` in `rgl_config.ini` of the original | Seconds from the beginning of a jump until the next jump or kick. |
| `agent.loads_on_the_way` | 0 | 0, 1 | `can_reload_while_moving` in `module.ini` of the original | With 1, whoever aims or loads a crossbow or a firearm goes on meanwhile, but slowly. |
| `agent.opens` | 5 | 0, 100 | fixed in the program of the original | Metres from the eyes of the player to a chest that he can open. |
| `agent.radius` | 0.37 | 0, 10 | fixed in the program of the original | Metres around his middle that belong to him. Others stay outside. |
| `agent.runs_by_skills` | 0 | 0, 1 | `can_run_faster_with_skills` in `module.ini` of the original | With 1, agility and athletics make people on foot faster than usual, and what they carry slower. |
| `agent.switches_again` | 1 | 0, 60 | `fToggleItemModeCooldown` in `rgl_config.ini` of the original | Seconds until somebody can use his weapon in yet another way. |
| `agent.turns_less_online` | 0 | 0, 1 | `restrict_attacks_more_in_multiplayer` in `module.ini` of the original | With 1, whoever thrusts or strikes from above in multiplayer turns by 11 radians a second at most, and not by 16. |

<a id="ai"></a>
## `ai`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `ai.apart` | 1 | 0.1, 100 | not compared with the original yet | Metres between two people of a division that holds a place. |
| `ai.breaks` | 15 | 0, 1000 | not compared with the original yet | Metres from the enemy at which a division that charges breaks its rows, and each goes for his own. |
| `ai.close` | 4 | 0, 1000 | not compared with the original yet | Metres within which he takes a weapon for fighting nearby instead. |
| `ai.eyes` | 1.6 | 0, 100 | not compared with the original yet | Metres from the feet of somebody to his eyes and to what others see of him, if nothing is known of his bones. |
| `ai.guards` | 6 | 0, 1000 | not compared with the original yet | Metres within which he goes for an enemy though he is told to hold a place. |
| `ai.holds` | 0.18 | 0, 60 | measured, its rule is still missing | Seconds at most that he holds a strike that is ready before he releases it. |
| `ai.looks` | 2000 | 1, 1000000 | chosen for this engine | At how many heads all who are not alarmed look in a step, to find an enemy, if more than 1000 people are there. Whoever does not get done goes on in the next one. The original has no such limit, and there is none here either with up to 1000. |
| `ai.mounts` | 20 | 0, 1000 | not compared with the original yet | Metres from which somebody goes to a horse without a rider when he is told to ride. |
| `ai.moves` | 0.2 | 0, 60 | not compared with the original yet | Seconds until he decides again where to go. |
| `ai.parries` | 0.5 | 0, 1 | not compared with the original yet | How likely he is to parry a strike that he sees coming. |
| `ai.rests` | 1.36 | 0, 60 | measured, its rule is still missing | Seconds at most from the end of a strike until he readies the next one. |
| `ai.row` | 10 | 1, 1000 | not compared with the original yet | How many of them stand side by side. |
| `ai.shares` | 1.5 | 0, 1000 | not compared with the original yet | Metres farther that he goes for an enemy whom nobody else fights, for each one who fights a nearer one. |
| `ai.shoots` | 60 | 0, 1000 | not compared with the original yet | Metres from which on somebody shoots at an enemy instead of coming closer. |
| `ai.thinks` | 0.5 | 0.02, 60 | not compared with the original yet | Seconds until somebody looks again for whom to fight and what to do. |

<a id="blow"></a>
## `blow`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `blow.bends` | off |  | chosen for this engine | The trunk of somebody who is pushed gives way at once, before the movement that answers it gets going. |

<a id="camera"></a>
## `camera`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `camera.can_move` | 1 | 0, 1 | `can_adjust_camera_distance` in `module.ini` of the original | Whether the player can move it so: 1 or 0. |
| `camera.crouching` | 1.1 | 0, 100 | fixed in the program of the original | The same for somebody who crouches. |
| `camera.distance` | 1.3 | 0, 100 | fixed in the program of the original | Metres from there back to the camera, at first. |
| `camera.distance_least` | 0.7 | 0, 100 | fixed in the program of the original | As near as the player can bring it. |
| `camera.distance_most` | 1.6 | 0, 100 | fixed in the program of the original | As far as the player can bring it. |
| `camera.distance_riding` | 0.1 | 0, 100 | fixed in the program of the original | How much farther it is behind a rider. |
| `camera.follows` | 11 | 0, 1000 | fixed in the program of the original | How quickly it goes there: the share of the way in a second. |
| `camera.fov` | 75 | 1, 179 | fixed in the program of the original | Degrees that are seen from the lower to the upper edge of the picture. |
| `camera.fov_near` | 37 | 1, 179 | fixed in the program of the original | The same while the player looks closer. |
| `camera.gap` | 0.6 | 0, 100 | fixed in the program of the original | Metres that it stays before a wall, counted from a little before the player. |
| `camera.height` | 1.6 | 0, 100 | fixed in the program of the original | Metres from the feet of the player up to what the camera of a mission turns around. It grows with his size. |
| `camera.moves` | 2.1 | 0, 1000 | fixed in the program of the original | Metres a second that it moves as long as the player holds + or - of the number pad. |
| `camera.nearest` | 0.25 | 0, 100 | fixed in the program of the original | Metres that a wall behind the player leaves it at least. |
| `camera.no_zoom` | 0 | 0, 1 | `disable_zoom` in `module.ini` of the original | With 1 the player cannot look closer. |
| `camera.pitch` | -0.2 | -1.5, 1.5 | fixed in the program of the original | Radians upwards that the player looks when a mission begins. |
| `camera.raises` | 0.37 | 0, 10 | fixed in the program of the original | How far above what it turns around the middle of the picture is, for each metre of the distance. |
| `camera.riding` | 1 | 0, 100 | fixed in the program of the original | The same for a rider, without his horse. |
| `camera.riding_by_size` | 1.35 | 0, 100 | fixed in the program of the original | What a horse of the usual size adds to it. |
| `camera.sensitivity` | 0.5 | 0, 1 | `fMouseSensitivity` in `rgl_config.ini` of the original | How much the mouse turns the view of a mission, from 0 to 1. |
| `camera.zooms` | 5.83 | 0, 1000 | fixed in the program of the original | How often a second it could go from one to the other. |

<a id="fight"></a>
## `fight`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `fight.crush_through` | 2.4 | 0, 1000 | `crush_through_treshold` in `module.ini` of the original | How many times as heavy as what somebody holds up a strike has to be to go through it, if its weapon has `itp_crush_through`. |
| `fight.extra_reduces` | 1 | 0, 1000 | `extra_penetration_factor_reduction` in `module.ini` of the original | The same for the hundredths. |
| `fight.extra_soak` | 1 | 0, 1000 | `extra_penetration_factor_soak` in `module.ini` of the original | What the first share is multiplied by for a weapon with `itp_extra_penetration`. |
| `fight.fist` | 2 | 0, 1000 | fixed in the program of the original | Points of damage of a fist. |
| `fight.fist_by_strength` | 0.3 | 0, 1000 | fixed in the program of the original | What each point of strength adds to that. |
| `fight.friend_from` | 0.45 | 0, 1 | `fMinActionProgressForAllyCollision` in `rgl_config.ini` of the original | The share of a strike after which a friend stops it. It does nothing to him. |
| `fight.friend_until` | 0.6 | 0, 1 | `fMaxActionProgressForAllyCollision` in `rgl_config.ini` of the original | The share after which it goes past friends. |
| `fight.from` | 0.2 | 0, 1 | fixed in the program of the original | The share of a strike from a side or from above after which it can hit. A thrust always can. |
| `fight.interrupts` | 3 | 0, 1000 | `damage_interrupt_attack_threshold` in `module.ini` of the original | Damage from which on somebody stops his own strike when he is hit. A strike that does less bounces off. |
| `fight.interrupts_online` | 1 | 0, 1000 | `damage_interrupt_attack_threshold_mp` in `module.ini` of the original | The same where several people play. |
| `fight.kick` | 0.35 | 0, 1000 | fixed in the program of the original | What a kick does without armor, for each point of strength and for 10 more. |
| `fight.kick_again` | 1.8 | 0, 60 | `fKickCooldown` in `rgl_config.ini` of the original | Seconds from the beginning of a kick until the next kick or jump. |
| `fight.kick_range` | 0.16 | 0, 10 | `fKickRange` in `rgl_config.ini` of the original | How near to the place 0.6 metres before whoever kicks somebody has to stand to be hit: the square of the metres. |
| `fight.not_in_the_air` | 0 | 0, 1 | `disable_attack_while_jumping` in `module.ini` of the original | With 1, nobody readies a strike while he is in the air. |
| `fight.power_strike` | 0.08 | 0, 10 | `skl_power_strike` in `skills.txt` of the original | The share by which each level of power strike adds to the damage of a strike. |
| `fight.proficiency` | 0.0015 | 0, 100 | fixed in the program of the original | What each point of proficiency adds to that share. |
| `fight.prop_by_bonus` | 1.1 | 0, 1000 | `fBonusDamageToPropsFactor` in `rgl_config.ini` of the original | The same for a weapon with `itp_bonus_against_shield`. |
| `fight.prop_by_missile` | 0.1 | 0, 1000 | `fRangedDamageToPropsFactor` in `rgl_config.ini` of the original | What is left of the damage of something that was shot or thrown at a prop, as a factor. |
| `fight.prop_from` | 0.4 | 0, 1 | `fMinActionProgressForPropCollisionSwingLeft` in `rgl_config.ini` of the original | The share of a strike after which it can hit a prop. |
| `fight.prop_until` | 0.8 | 0, 1 | `fMaxActionProgressForPropCollisionSwingLeft` in `rgl_config.ini` of the original | The share after which it cannot hit a prop any more. |
| `fight.prop_until_over` | 0.75 | 0, 1 | `fMaxActionProgressForPropCollisionOverswing` in `rgl_config.ini` of the original | The same for a strike from above. |
| `fight.reduces_blunt` | 0.75 | 0, 1000 | `armor_reduction_factor_against_blunt` in `module.ini` of the original | The same for something blunt. |
| `fight.reduces_cut` | 1 | 0, 1000 | `armor_reduction_factor_against_cut` in `module.ini` of the original | For each point of armor, the hundredths by which what is left of a cut gets less. |
| `fight.reduces_pierce` | 0.5 | 0, 1000 | `armor_reduction_factor_against_pierce` in `module.ini` of the original | The same for a thrust with a point. |
| `fight.soak_blunt` | 0.5 | 0, 1000 | `armor_soak_factor_against_blunt` in `module.ini` of the original | The same for something blunt. |
| `fight.soak_cut` | 0.8 | 0, 1000 | `armor_soak_factor_against_cut` in `module.ini` of the original | The share of the armor that is taken off the damage of a cut. |
| `fight.soak_pierce` | 0.65 | 0, 1000 | `armor_soak_factor_against_pierce` in `module.ini` of the original | The same for a thrust with a point. |
| `fight.speed_power` | 2 | 1, 2 | `melee_damage_speed_power` in `module.ini` of the original | The power by which the damage of a strike goes with the speed at which both meet. |
| `fight.strength` | 0.2 | 0, 100 | fixed in the program of the original | Points of damage that each point of strength adds. |
| `fight.thick` | 0.1 | 0, 1 | fixed in the program of the original | Metres around the line of a weapon that hit. |
| `fight.unskilled` | 0.85 | 0, 100 | fixed in the program of the original | The share of the damage for somebody whose proficiency is 0. |
| `fight.until` | 0.9 | 0, 1 | fixed in the program of the original | The share after which no strike can hit any more. |

<a id="horse"></a>
## `horse`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `horse.charge` | 1 | 0, 1000 | `horse_charge_damage_multiplier` in `module.ini` of the original | The damage of a horse that runs into somebody, as a factor. |
| `horse.couched` | 0.65 | 0, 1000 | `couched_lance_damage_multiplier` in `module.ini` of the original | The damage of a lance under the arm of a rider, as a factor. |
| `horse.jumps_again` | 4 | 0, 60 | `fHorseJumpCooldown` in `rgl_config.ini` of the original | Seconds from the beginning of a jump until a horse can jump again. |
| `horse.rears` | 1 | 0, 1 | `horses_rear_with_attack` in `module.ini` of the original | With 1, a horse rears that runs into the thrust of a long weapon. |
| `horse.runs_down` | 3.5 | 0, 1000 | `fHorseBumpMinSpeed` in `rgl_config.ini` of the original | Metres a second from which on a horse runs into people instead of pushing them aside. |
| `horse.stopped_by` | 1.3 | 0, 100 | `fLancePikeEffectMinLength` in `rgl_config.ini` of the original | Metres that such a weapon is long at least. |
| `horse.stopped_from` | 3 | 0, 1000 | `lance_pike_effect_speed` in `module.ini` of the original | Metres a second from which on a horse rears that runs into the thrust of a long weapon. |

<a id="lamps"></a>
## `lamps`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `lamps.brightest` | 0 | 0, 100 | chosen for this engine | The most light that one lamp gives to a surface, where 1 is white. It keeps wood and iron beside a fire from turning white. From half of it on, light comes near it ever more slowly. 0 is no limit. |
| `lamps.fires` | 0 | 0, 4 | chosen for this engine | How bright fires are that the scene has no lamp for. With 0 they light nothing, as in the original. With 1 they are as bright as their flames are large. |
| `lamps.hidden` | 1 | 0, 4 | chosen for this engine | How bright lamps are that stand where nothing burns. Scenes have them to brighten a room, and they cast no shadows. |
| `lamps.shadow_size` | 512 | 128, 2048 | chosen for this engine | How fine the shadows of lamps are, in texels along the edge of each of the six maps of a lamp. |
| `lamps.shadows` | 0 | 0, 8 | chosen for this engine | How many lamps cast shadows. Those come first whose light covers most of the picture. |

<a id="level"></a>
## `level`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `level.10` | 13010 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.11` | 16161 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.12` | 19806 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.13` | 24007 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.14` | 28832 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.15` | 34362 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.16` | 40682 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.17` | 47892 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.18` | 56103 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.19` | 65441 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.2` | 600 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.20` | 77233 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.21` | 90809 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.22` | 106425 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.23` | 124371 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.24` | 144981 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.25` | 168636 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.26` | 195769 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.27` | 226879 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.28` | 262533 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.29` | 303381 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.3` | 1360 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.30` | 350164 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.31` | 412091 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.32` | 484440 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.33` | 568947 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.34` | 667638 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.35` | 782877 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.36` | 917424 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.37` | 1074494 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.38` | 1257843 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.39` | 1471851 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.4` | 2296 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.40` | 1721626 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.41` | 2070551 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.42` | 2489361 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.43` | 2992033 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.44` | 3595340 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.45` | 4319408 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.46` | 5188389 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.47` | 6231267 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.48` | 7482821 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.49` | 8984785 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.5` | 3426 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.50` | 11236531 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.51` | 14051314 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.52` | 17569892 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.53` | 21968216 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.54` | 27466220 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.55` | 34338824 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.56` | 42929680 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.57` | 53668348 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.58` | 67091784 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.59` | 83871184 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.6` | 4768 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.60` | 160204608 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.61` | 320304608 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.62` | 644046016 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.63` | 2050460032 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.7` | 6345 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.8` | 8179 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |
| `level.9` | 10297 | 0, 1000000000000000 | fixed in the program of the original | The experience that this level needs. |

<a id="map"></a>
## `map`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `map.above` | 1 | 0, 100 | fixed in the program of the original | Units above the party that the view follows, where it looks. |
| `map.battle_falls` | 3 | 0, 1000 | fixed in the program of the original | How easily a blow in such a battle fells somebody: the chance is this, divided by 15 and three quarters of his level. For heroes it is divided by 10 more. |
| `map.battle_first` | 0.1 | 0, 1000 | fixed in the program of the original | Hours until the first round of a battle among others. |
| `map.battle_round` | 0.36 | 0.01, 1000 | fixed in the program of the original | Hours from one round to the next, at least. |
| `map.battle_round_varies` | 0.36 | 0, 1000 | fixed in the program of the original | How many more it can be. |
| `map.begins` | 6 | 0, 24 | fixed in the program of the original | The hour of the day at which a campaign begins. |
| `map.count` | 13.2 | 0, 1000 | measured, its rule is still missing | How large the number of people beside a party is, one unit away from the eye. |
| `map.dawn` | 4 | 0, 24 | `fDayStartHour` in `module_config.ini` of the original | The hour at which the night ends. |
| `map.distance` | 175 | 1, 10000 | `map_max_distance` in `module.ini` of the original | The same when it is farthest away. |
| `map.dusk` | 20 | 0, 24 | `fDayEndHour` in `module_config.ini` of the original | The hour at which it begins. |
| `map.east` | 180 | -100000, 100000 | `map_max_x` in `module.ini` of the original | How far to the east the view goes. |
| `map.far` | 300 | 1, 10000 | fixed in the program of the original | Units from the eye to the end of what is drawn. |
| `map.first_distance` | 5 | 0.01, 10000 | fixed in the program of the original | The same at the beginning. |
| `map.fov` | 40 | 5, 150 | fixed in the program of the original | Degrees that the picture shows from its lower to its upper edge. |
| `map.gait` | 2.3 | 0, 100 | fixed in the program of the original | How often the legs of whoever walks go round in a second. |
| `map.ground.bridge` | 1 | 0, 10 | fixed in the program of the original | The share of the speed in bridges. |
| `map.ground.desert` | 1 | 0, 10 | fixed in the program of the original | The share of the speed in desert. |
| `map.ground.desert_forest` | 0.7 | 0, 10 | fixed in the program of the original | The share of the speed in woods in the desert. |
| `map.ground.forest` | 0.7 | 0, 10 | fixed in the program of the original | The share of the speed in woods. |
| `map.ground.mountain_forest` | 0 | 0, 10 | not compared with the original yet | The share of the speed in woods in the mountains. Nobody can go where it is 0. |
| `map.ground.plain` | 1 | 0, 10 | fixed in the program of the original | The share of the speed in plains. |
| `map.ground.snow` | 1 | 0, 10 | fixed in the program of the original | The share of the speed in snow. |
| `map.ground.snow_forest` | 0.7 | 0, 10 | fixed in the program of the original | The share of the speed in woods in the snow. |
| `map.ground.steppe` | 1 | 0, 10 | fixed in the program of the original | The share of the speed in steppe. |
| `map.ground.steppe_forest` | 0.7 | 0, 10 | fixed in the program of the original | The share of the speed in woods in the steppe. |
| `map.ground_reach` | 10 | 0.1, 1000 | fixed in the program of the original | Units that a texture of the ground reaches. |
| `map.hours_by_second` | 0.25 | 0.001, 100 | `time_multiplier` in `module.ini` of the original | Hours that pass on the map in a second. |
| `map.hurry` | 10 | 1, 100 | fixed in the program of the original | How many times faster time goes while Space and Ctrl are down together. |
| `map.name` | 0.78 | 0, 10 | measured, its rule is still missing | How large the names of villages are, for a view that is as far away as they are. |
| `map.name_large` | 1.6 | 0, 10 | measured, its rule is still missing | The same with `pf_label_large`, as towns have it. |
| `map.name_medium` | 1.17 | 0, 10 | measured, its rule is still missing | The same with `pf_label_medium`, as castles have it. |
| `map.name_near` | 16 | 0, 1000 | measured, its rule is still missing | Names grow with the distance of the view. It counts as so many units more, so that they do not vanish nearby. |
| `map.nearest` | 3.5 | 0.01, 1000 | `fMapCameraMinZoom` in `module_config.ini` of the original | Units from the eye to what it looks at, when it is nearest. |
| `map.north` | 145 | -100000, 100000 | `map_max_y` in `module.ini` of the original | How far to the north the view goes. |
| `map.push` | 0.1 | 0, 10 | fixed in the program of the original | How much it turns, or comes nearer, for each point that the mouse goes on beyond an edge of the window. |
| `map.reach` | 0.3 | 0, 100 | fixed in the program of the original | How near a party has to be to where he points, for him to point at it. In units. |
| `map.reach_town` | 0.6 | 0, 100 | fixed in the program of the original | The same for towns, castles, villages and others that stay where they are. |
| `map.river_direction` | 140 | -360, 360 | `map_river_direction` in `module.ini` of the original | Degrees by which the picture of rivers is turned. |
| `map.river_speed_x` | 0.01 | -10, 10 | `map_river_speed_x` in `module.ini` of the original | How far it moves along its width in a second, in parts of itself. |
| `map.river_speed_y` | -0.01 | -10, 10 | `map_river_speed_y` in `module.ini` of the original | The same along its height. |
| `map.sea_direction` | -40 | -360, 360 | `map_sea_direction` in `module.ini` of the original | Degrees by which foam is turned. |
| `map.sea_rotation` | 300 | -360, 360 | `map_sea_wave_rotation` in `module.ini` of the original | Degrees by which the waves of the sea are turned. They run around the middle of the map, and somewhere they meet. |
| `map.sea_speed_x` | 0.02 | -10, 10 | `map_sea_speed_x` in `module.ini` of the original | How far it moves along its width in a second, in parts of itself. |
| `map.sea_speed_y` | -0.02 | -10, 10 | `map_sea_speed_y` in `module.ini` of the original | The same along its height. |
| `map.sight` | 6.5 | 0.1, 1000 | `seeing_range` in `module.ini` of the original | How far a party sees, in units of the map. |
| `map.sight_night` | 0.5 | 0.01, 10 | fixed in the program of the original | The share of that which is left at night. |
| `map.sight_spotting` | 0.1 | 0, 1 | `skl_spotting` in `skills.txt` of the original | What each level of spotting adds. |
| `map.slide` | 10 | 0, 10000 | fixed in the program of the original | How fast W, A, S and D move the view: as if it were so many units farther away than it is. |
| `map.south` | -145 | -100000, 100000 | `map_min_y` in `module.ini` of the original | How far to the south the view goes. |
| `map.speed` | 2.6 | 0.01, 100 | fixed in the program of the original | How fast parties are on the map. How that hangs on their people is said in [the map](map.md#speed). |
| `map.speed_load` | 0.007 | 0, 10 | fixed in the program of the original | How much slower a party gets with each kilogram of goods that one of its people has to carry. |
| `map.speed_night` | 0.6 | 0.01, 10 | fixed in the program of the original | The share of the speed that is left at night. |
| `map.speed_pathfinding` | 0.03 | 0, 1 | `skl_pathfinding` in `skills.txt` of the original | What each level of path-finding adds. |
| `map.speed_ship` | 15 | 0.01, 1000 | fixed in the program of the original | Units that a ship goes in an hour. |
| `map.sun_moves` | 1 | 0, 1 | `bMapSunMoves` in `module_config.ini` of the original | 1 if the sun goes round with the hour, and 0 if it always stands in the north-east. |
| `map.tilt` | 0.23 | 0, 1.5707963267948966 | fixed in the program of the original | Radians by which the view looks down, before what its distance adds. |
| `map.tilt_by_distance` | 0.014 | 0, 10 | fixed in the program of the original | Radians that each unit of its distance adds. |
| `map.tilt_least` | 0.1 | 0, 1.5707963267948966 | `map_min_elevation` in `module.ini` of the original | Radians by which the view looks down at least. |
| `map.tilt_most` | 1.5707963267948966 | 0, 1.5707963267948966 | `map_max_elevation` in `module.ini` of the original | The same at most: this is straight down. |
| `map.tree_kinds` | 17 | 0, 26 | `map_tree_types` in `module.ini` of the original | How many of the meshes from `map_tree_a` on are used. |
| `map.tree_kinds_desert` | 4 | 0, 26 | `map_desert_tree_types` in `module.ini` of the original | The same from `desert_tree_a` on. |
| `map.tree_kinds_snow` | 3 | 0, 26 | `map_snow_tree_types` in `module.ini` of the original | The same from `snow_tree_a` on. |
| `map.tree_kinds_steppe` | 5 | 0, 26 | `map_steppe_tree_types` in `module.ini` of the original | The same from `steppe_tree_a` on. |
| `map.tree_size` | 1 | 0.01, 100 | fixed in the program of the original | How large a tree is, compared with its mesh. |
| `map.trees` | 1 | 0, 20 | fixed in the program of the original | Trees on each triangle of forest. |
| `map.turn` | 0.2217 | 0, 10 | fixed in the program of the original | How much each point that the pointer goes to the side turns the view, while the right button is down. |
| `map.turn_keys` | 1.1 | 0, 100 | fixed in the program of the original | The same for 1 and 3 of the number pad. |
| `map.west` | -180 | -100000, 100000 | `map_min_x` in `module.ini` of the original | How far to the west the view goes. |
| `map.wheel` | 0.2 | 0, 0.9 | fixed in the program of the original | The share of its distance that a turn of the wheel brings the view nearer or farther. |

<a id="party"></a>
## `party`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `party.companions` | 20 | 0, 1000000 | `base_companion_limit` in `module.ini` of the original | How many people the player's party can have before charisma and leadership add to it, if no script of the module says how many. |
| `party.companions_by_leadership` | 3 | 0, 1000000 | `skill_leadership_bonus` in `module.ini` of the original | What each level of leadership adds to it. |
| `party.join` | 2 | 0, 1000000 | fixed in the program of the original | What is added to these wages. |
| `party.join_wages` | 5 | 0, 1000000 | fixed in the program of the original | How many wages it costs to hire somebody, if no script of the module says the price. |
| `party.prisoner_price` | 20 | 0, 1000000 | fixed in the program of the original | What a prisoner brings, if no script of the module says it. |
| `party.prisoners_by_skill` | 5 | 0, 1000000 | `skill_prisoner_management_bonus` in `module.ini` of the original | How many prisoners each level of prisoner management allows, if no script of the module says how many. |
| `party.wage` | 25 | 0, 1000000 | fixed in the program of the original | The wage of a soldier before his level adds to it, if no script of the module says it. Heroes get none. |
| `party.wage_by_level` | 20 | 1, 1000000 | fixed in the program of the original | His level, multiplied by itself and divided by this, is added to the wage. |

<a id="picture"></a>
## `picture`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `picture.borderless` | off |  | fixed in the program of the original | Over the whole screen, the game is a window without a border, and the screen stays as it is. Going to another program is quicker then. Without it, the screen takes the size of `picture.width` and `picture.height`. |
| `picture.character_detail` | 0.5 | 0, 1 | `character_detail` in `rgl_config.txt` of the original | How much is seen from afar of people, horses, props and everything else that has coarser levels of detail. With 1, each of these levels begins three tenths farther away than with 0. |
| `picture.height` | 0 | 0, 16384 | fixed in the program of the original | The height that belongs to `picture.width`. |
| `picture.performance` | 2 | 0, 2 | chosen for this engine | What the window tells about how fast the game runs: 0 nothing, 1 the pictures a second, 2 that and what the time and the memory go into. Ctrl+F10 turns to the next one. |
| `picture.rate` | 90 | 0, 1000 | fixed in the program of the original | So many pictures a second at most, and 0 for as many as the computer can make. With `picture.vsync` the screen decides. |
| `picture.shows` | 0 | 0, 7 | chosen for this engine | What is seen: 0 the picture, 1 how far away everything is, 2 where surfaces face, 3 how they move, 4 the light of lamps that cast shadows, 5 where the sun gets to, 6 how much light arrives from all around, 7 where lamps get to. |
| `picture.vsync` | off |  | fixed in the program of the original | Each picture waits until the screen takes one, so that none is torn. There are as many as the screen shows then. |
| `picture.width` | 0 | 0, 16384 | fixed in the program of the original | How many pixels wide the screen is while the game has it to itself. With 0 here or for the height it is as wide and high as before. |
| `picture.windowed` | on |  | fixed in the program of the original | The game runs in a window, and otherwise over the whole screen. Alt+Enter changes that. |

<a id="proficiency_costs"></a>
## `proficiency_costs`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `proficiency_costs.100` | 3 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.125` | 4 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.150` | 6 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.20` | 1 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.200` | 11 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.250` | 20 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.300` | 35 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.40` | 1 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.400` | 105 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.60` | 2 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.74` | 2 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |
| `proficiency_costs.75` | 2 | 0, 1000000 | measured, its rule is still missing | Weapon points that one more of a proficiency costs when it is this high. Between two of these it lies on a straight line. |

<a id="remaster"></a>
## `remaster`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `remaster.memory` | 1024 | 64, 16384 | chosen for this engine | Megabytes that textures from `remaster` folders may take in one scene, in memory while they are read and then on the graphics card. If there are more, the largest are made smaller until they fit. |
| `remaster.on` | on |  | chosen for this engine | Models and textures from the `remaster` folders of plugins, in place of those of the game. |
| `remaster.texture_size` | 2048 | 256, 4096 | chosen for this engine | The longest side of a texture from a `remaster` folder, in pixels. Larger ones are made smaller while a scene loads. |

<a id="shadows"></a>
## `shadows`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `shadows.everybody` | off |  | chosen for this engine | Everything throws shadows on everything, also people on each other, out to 80 metres. They are sharper, and are drawn anew for each picture. This takes the place of the shadows of the original, and large battles take much longer with it. |
| `shadows.people` | on |  | `enable_character_shadows` in `rgl_config.txt` of the original | People and horses have a shadow on the ground, if they are near the camera. |
| `shadows.people_detail` | 0.5 | 0, 1 | `character_shadow_detail` in `rgl_config.txt` of the original | How good the shadows of people are, and how many have one: some 24 up to 0.5, 48 up to 0.75, and 64 above that. |
| `shadows.people_rate` | 8 | 0, 30 | `fFakeCharacterShadowMinUpdateRate` in `rgl_config.ini` of the original | How many times in a second the shadow of somebody is drawn anew at least, however far away he is. Near ones are drawn up to 25 times. |
| `shadows.scene` | on |  | `enable_environment_shadows` in `rgl_config.txt` of the original | Houses, plants and the ground throw shadows. They are drawn once, when the scene begins, so what moves later has none there. |
| `shadows.scene_size` | 1024 | 256, 8192 | `iShadowMapTextureSize` in `rgl_config.ini` of the original | How fine the shadows of the scene are. Their picture has twice as many texels along its edge, and covers the whole scene. What is changed here counts from the next scene on. |

<a id="shot"></a>
## `shot`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `shot.as_firearm` | 0 | 0, 1 | `use_crossbow_as_firearm` in `module.ini` of the original | With 1, crossbows and firearms go astray by other numbers, and a crossbow is loaded on the way. |
| `shot.friction` | 0.002 | 0, 1 | `air_friction_arrow` in `module.ini` of the original | How much the air slows an arrow, by the square of its speed. |
| `shot.friction_bullet` | 0.002 | 0, 1 | `air_friction_bullet` in `module.ini` of the original | The same for a bullet. |
| `shot.lies` | 180 | 0, 86400 | `fMissileItemPruneTime` in `rgl_config.ini` of the original | Seconds for which something that was shot stays where it has hit. |
| `shot.loads_in_parts` | 0 | 0, 1 | `use_phased_reload` in `module.ini` of the original | With 1, whoever plays alone and was kept from loading a firearm goes on where he was. |
| `shot.penetrates` | 30 | 0, 10000 | `shield_penetration_offset` in `module.ini` of the original | Points of damage that a missile needs to go through a shield that resists nothing. |
| `shot.penetrates_by_shield` | 3 | 0, 10000 | `shield_penetration_factor` in `module.ini` of the original | What each point of the shield adds to that. |
| `shot.pistol_at_once` | 0 | 0, 1 | `shorter_pistol_aiming` in `module.ini` of the original | With 1, a pistol shoots as soon after it was raised as a crossbow. |
| `shot.power_draw` | 0.14 | 0, 10 | `skl_power_draw` in `skills.txt` of the original | The share by which each level of power draw adds to the damage of a bow. |
| `shot.power_throw` | 0.1 | 0, 10 | `skl_power_throw` in `skills.txt` of the original | The share by which each level of power throw adds to the damage of what is thrown. |
| `shot.speed_power` | 1.9 | 1, 2 | `missile_damage_speed_power` in `module.ini` of the original | The power by which the damage of a missile goes with what is left of its speed. |

<a id="text"></a>
## `text`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `text.messages` | 100 | 1, 200 | `maximum_number_of_notification_messages` in `module.ini` of the original | How many messages are on the left of the screen at once. With more of them, the oldest ones are gone at once. |

<a id="trade"></a>
## `trade`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `trade.margin` | 1.25 | 0, 1000 | fixed in the program of the original | What a merchant puts on the value of a thing, as a share of it, if no script of the module says the price. |
| `trade.margin_by_skill` | 0.06 | 0, 1 | fixed in the program of the original | The share of that which each level of trade takes away. |
| `trade.margin_disliked` | 3 | 0, 1000 | fixed in the program of the original | How many times that is added with a faction that hates him as much as it can. |
| `trade.margin_goods` | 0.25 | 0, 1000 | fixed in the program of the original | What a merchant puts on the value of trade goods and food instead. |
| `trade.margin_goods_by_skill` | 0.01 | 0, 1 | fixed in the program of the original | What each level of trade takes away from that. |
| `trade.margin_liked` | 0.5 | 0, 1 | fixed in the program of the original | The share of what he puts on that goes away with a faction that likes the player as much as it can. |
| `trade.margin_selling` | 1.9 | 0, 1000 | fixed in the program of the original | How many times as large it is when the player sells. |

<a id="troop"></a>
## `troop`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `troop.attribute_by_skill` | 3 | 1, 1000 | `ui_explanation_strength` in `ui.csv` of the original | How much of its attribute each level of a skill needs, where points are spent. |
| `troop.attributes_by_level` | 1 | 0, 1000 | `attribute_points_per_level` in `module.ini` of the original | Points for attributes that a hero gets with each level. |
| `troop.baggage` | 30 | 0, 1000 | fixed in the program of the original | Places for baggage without any skill. |
| `troop.baggage_by_skill` | 6 | 0, 100 | `skl_inventory_management` in `skills.txt` of the original | What each level of inventory management adds to it. |
| `troop.baggage_of_soldiers` | 90 | 0, 1000 | fixed in the program of the original | Places for baggage of a troop that is no hero. |
| `troop.experience` | 100 | 1, 1000000 | chosen for this engine | Hundredths of the experience that levels need, for all of them at once. |
| `troop.experience_of_heroes` | 2 | 0, 1000 | `hero_xp_multiplier` in `module.ini` of the original | The same for other heroes. |
| `troop.experience_of_player` | 2 | 1, 10 | `player_xp_multiplier` in `module.ini` of the original | What the experience of the player for bringing down an enemy is multiplied by. |
| `troop.experience_of_soldiers` | 3 | 0, 1000 | `regulars_xp_multiplier` in `module.ini` of the original | The same for ordinary soldiers. |
| `troop.first_attributes` | 4 | 0, 1000 | fixed in the program of the original | Points for attributes that a new character has. For skills he has as many as his intelligence. |
| `troop.first_proficiencies` | 10 | 0, 1000 | fixed in the program of the original | Weapon points that a new character has. |
| `troop.gold_teaches_least` | 75 | 0, 10000 | not compared with the original yet | Hundredths of the gold that `add_gold_as_xp` makes into experience, at least. |
| `troop.gold_teaches_most` | 114 | 0, 10000 | not compared with the original yet | The same at most. |
| `troop.health` | 35 | 1, 10000 | fixed in the program of the original | Health of somebody without any strength or skill. Each point of strength adds one. |
| `troop.health_by_ironflesh` | 2 | 0, 1000 | `skl_ironflesh` in `skills.txt` of the original | What each level of ironflesh adds to it. |
| `troop.proficiencies_by_agility` | 5 | 0, 1000 | `ui_explanation_agility` in `ui.csv` of the original | Weapon points that come with a point spent on agility. |
| `troop.proficiencies_by_level` | 10 | 0, 1000 | `weapon_points_per_level` in `module.ini` of the original | The same for proficiencies. |
| `troop.proficiency` | 60 | 0, 1000 | `skl_weapon_master` in `skills.txt` of the original | How far a proficiency can rise without weapon master. |
| `troop.proficiency_by_skill` | 40 | 0, 1000 | `skl_weapon_master` in `skills.txt` of the original | What each level of weapon master adds to it. |
| `troop.skills_by_intelligence` | 1 | 0, 1000 | `ui_explanation_intelligence` in `ui.csv` of the original | Points for skills that come with a point spent on intelligence. |
| `troop.skills_by_level` | 1 | 0, 1000 | `skill_points_per_level` in `module.ini` of the original | The same for skills. |
| `troop.wounded_hero` | 15 | 0, 100 | `hero_wounded_treshold` in `module.ini` of the original | Hundredths of health below which a companion or a lord counts as wounded. |
| `troop.wounded_player` | 5 | 0, 100 | `player_wounded_treshold` in `module.ini` of the original | The same for the player. |

<a id="walk"></a>
## `walk`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `walk.ahead` | 0.3 | 0, 10 | fixed in the program of the original | How many metres from his middle a wall stops him that he walks into, for somebody who is 1.8 m high. Taller people have more, as with the next three. |
| `walk.brakes` | off |  | chosen for this engine | He slows down before a wall. Without it, he goes on until it stops him. |
| `walk.climbs` | 0.7 | 0.1, 1 | fixed in the program of the original | The share of his speed that he has on his way up steps, and for a while after that. On a slope he loses 0.8 of it for each metre that he gets higher on a metre of the slope. With 1 neither makes a difference. |
| `walk.first` | 0.833 | 0.1, 1 | fixed in the program of the original | The share of his speed that he has for the first two seconds on his way. It takes another second to all of it. With 1 he has it from the start. |
| `walk.gains` | 7.33 | 0.1, 1000 | fixed in the program of the original | How quickly somebody gets faster, in metres a second for each second. That is for an agility of 5 and nothing to carry. A graph that says `change` for its speed has its own. |
| `walk.head` | 1.75 | 0.1, 10 | fixed in the program of the original | How many metres above the ground there has to be room for him. |
| `walk.loses` | 7.33 | 0.1, 1000 | fixed in the program of the original | How quickly he gets slower, in the same way. |
| `walk.side` | 0.3 | 0.01, 10 | fixed in the program of the original | How many metres of room he needs to each side of his middle. |
| `walk.steepest` | 66.4 | 0, 89 | chosen for this engine | How many degrees steep a slope may be that he gets up. |
| `walk.step` | 0.52 | 0, 10 | chosen for this engine | How many metres a step may rise. |
| `walk.turn_gains` | 0 | 0, 1000 | chosen for this engine | How quickly his turning gets faster and slower, in radians a second for each second. With 0 it does at once. |
| `walk.turns` | 4.8 | 0, 1000 | fixed in the program of the original | How fast he turns at most, in radians a second. A graph that says `turns` has its own. |
