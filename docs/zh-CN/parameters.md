# 引擎的参数

[README](../../README.zh-CN.md) · [Lua 插件](script.md) · **参数** · [全部函数](script-api.md) · [English](../parameters.md)

这一页由引擎按代码里的清单写出来。这里的每个值都可以在游戏运行时改。表里写明开始时的值从哪里来：写着“量出来的”和“还没有照原版核对”的，可能和原版不同，尤其是设置和 Native 不一样的模组。

| 谁 | 怎样改 |
|---|---|
| 模组 | 写在它的 `module.ini` 里，限于从那里来的 |
| 插件 | [`plugin.set_parameter("walk.brakes", true)`](script-api.md#plugin-set-parameter)，插件运行期间有效 |
| 玩家 | 在设置文件的 `engine` 下面写：`{ "engine": { "walk.brakes": true } }` |
| AI | 用 [`values`](ai-tools.md#values)，写 `{ "set": { "engine.walk.brakes": true } }` |

几方都改了同一个时，表里靠下的算。两个插件都改了时，后改的算；AI 算作玩家。[`plugin.parameters()`](script-api.md#plugin-parameters) 列出现在的值，也说明是谁改的。

<a id="action"></a>
## `action`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `action.blend` | 0.1 | 0, 1 | 原版程序里写死的 | `arf_blend_in_` 每一级是多少秒，按平常的速度算。新动作和换之前的姿势混合这么久。 |

<a id="agent"></a>
## `agent`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `agent.dropped` | 180 | 1, 86400 | 原版 `module.ini` 里的 `mission_object_prune_time` | 丢下的武器在地上留多少秒。 |
| `agent.dropped_by_all` | 500 | 0, 4096 | 原版 `rgl_config.ini` 里的 `iMaxNumPrunableMissionObjects` | 人丢下的东西，一个场景里最多留多少件。先丢的先没。 |
| `agent.falls` | 1 | 0, 1000 | 原版 `module.ini` 里的 `fall_damage_multiplier` | 坠落的伤害乘多少。 |
| `agent.jumps` | 4.5 | 0, 100 | 原版程序里写死的 | 起跳时每秒向上多少米。 |
| `agent.jumps_again` | 2 | 0, 60 | 原版 `rgl_config.ini` 里的 `fJumpCooldown` | 从起跳开始，隔多少秒才能再跳或再踢。 |
| `agent.loads_on_the_way` | 0 | 0, 1 | 原版 `module.ini` 里的 `can_reload_while_moving` | 写 1 时，瞄准或装填弩和枪时还能走，只是慢。 |
| `agent.opens` | 5 | 0, 100 | 原版程序里写死的 | 箱子离玩家的眼睛多少米以内能打开。 |
| `agent.radius` | 0.37 | 0, 10 | 原版程序里写死的 | 身体中间往外多少米是他占的地方，别人进不来。 |
| `agent.runs_by_skills` | 0 | 0, 1 | 原版 `module.ini` 里的 `can_run_faster_with_skills` | 写 1 时，敏捷和跑动让步行的人快得更多，负重也让他们慢得更多。 |
| `agent.switches_again` | 1 | 0, 60 | 原版 `rgl_config.ini` 里的 `fToggleItemModeCooldown` | 换过武器的用法以后，隔多少秒才能再换。 |
| `agent.turns_less_online` | 0 | 0, 1 | 原版 `module.ini` 里的 `restrict_attacks_more_in_multiplayer` | 写 1 时，联机中直刺和从上打的人每秒最多转 11 弧度，不是 16。 |

<a id="ai"></a>
## `ai`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `ai.apart` | 1 | 0.1, 100 | 还没有照原版核对 | 列队时两个人相隔多少米。 |
| `ai.breaks` | 15 | 0, 1000 | 还没有照原版核对 | 冲锋的分队离敌人多少米时散开队列，各找各的对手。 |
| `ai.close` | 4 | 0, 1000 | 还没有照原版核对 | 敌人近到多少米时，他换成近战武器。 |
| `ai.eyes` | 1.6 | 0, 100 | 还没有照原版核对 | 不知道一个人的骨骼时，他的眼睛离脚多少米，别人看他时也看这个高度。 |
| `ai.guards` | 6 | 0, 1000 | 还没有照原版核对 | 奉命守在一处时，敌人进到多少米以内他会上去打。 |
| `ai.holds` | 0.18 | 0, 60 | 量出来的，还没有换成规则 | 武器举好以后，最多再等多少秒挥出去。 |
| `ai.looks` | 2000 | 1, 1000000 | 引擎自己定的 | 人数超过 1000 时，还没有警觉的人找敌人，一步里总共看多少个头。没看完的下一步接着看。原版没有这个上限，1000 人以内这里也没有。 |
| `ai.mounts` | 20 | 0, 1000 | 还没有照原版核对 | 听到上马的命令时，多少米以内没人骑的马他会过去骑。 |
| `ai.moves` | 0.2 | 0, 60 | 还没有照原版核对 | 隔多少秒重新决定往哪里走。 |
| `ai.parries` | 0.5 | 0, 1 | 还没有照原版核对 | 看见对方出手时，有几成机会去挡。 |
| `ai.rests` | 1.36 | 0, 60 | 量出来的，还没有换成规则 | 一次出手收完以后，最多隔多少秒再举起武器。 |
| `ai.row` | 10 | 1, 1000 | 还没有照原版核对 | 列队时一排站几个人。 |
| `ai.shares` | 1.5 | 0, 1000 | 还没有照原版核对 | 近的敌人每已经有一个自己人在打，他宁可多走多少米去找别人。 |
| `ai.shoots` | 60 | 0, 1000 | 还没有照原版核对 | 敌人在多少米以内时，会射箭的人站住射，不再靠近。 |
| `ai.thinks` | 0.5 | 0.02, 60 | 还没有照原版核对 | 隔多少秒重新想一次打谁、做什么。 |

<a id="blow"></a>
## `blow`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `blow.bends` | 关 |  | 引擎自己定的 | 挨推的人躯干立刻顺着力弯一下，不等应对的动作开始。 |

<a id="camera"></a>
## `camera`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `camera.can_move` | 1 | 0, 1 | 原版 `module.ini` 里的 `can_adjust_camera_distance` | 玩家能不能这样移动镜头：1 或 0。 |
| `camera.crouching` | 1.1 | 0, 100 | 原版程序里写死的 | 蹲着时是多少米。 |
| `camera.distance` | 1.3 | 0, 100 | 原版程序里写死的 | 镜头一开始离那里多少米。 |
| `camera.distance_least` | 0.7 | 0, 100 | 原版程序里写死的 | 玩家最近能拉到多少米。 |
| `camera.distance_most` | 1.6 | 0, 100 | 原版程序里写死的 | 玩家最远能拉到多少米。 |
| `camera.distance_riding` | 0.1 | 0, 100 | 原版程序里写死的 | 骑马时再远多少米。 |
| `camera.follows` | 11 | 0, 1000 | 原版程序里写死的 | 镜头让开墙有多快：一秒走完剩下路程的多少倍。 |
| `camera.fov` | 75 | 1, 179 | 原版程序里写死的 | 从画面下边到上边看到多少度。 |
| `camera.fov_near` | 37 | 1, 179 | 原版程序里写死的 | 拉近看时是多少度。 |
| `camera.gap` | 0.6 | 0, 100 | 原版程序里写死的 | 镜头在墙前面多少米停下，从玩家身前一点算起。 |
| `camera.height` | 1.6 | 0, 100 | 原版程序里写死的 | 任务里的镜头绕着玩家脚底往上多少米的地方转。跟着体型变。 |
| `camera.moves` | 2.1 | 0, 1000 | 原版程序里写死的 | 按住小键盘的 + 或 - 时，镜头每秒移动多少米。 |
| `camera.nearest` | 0.25 | 0, 100 | 原版程序里写死的 | 玩家背后有墙时，镜头至少留多少米。 |
| `camera.no_zoom` | 0 | 0, 1 | 原版 `module.ini` 里的 `disable_zoom` | 写 1 时玩家不能拉近看。 |
| `camera.pitch` | -0.2 | -1.5, 1.5 | 原版程序里写死的 | 任务开始时玩家往上看多少弧度。 |
| `camera.raises` | 0.37 | 0, 10 | 原版程序里写死的 | 离得每远一米，画面中间比绕着转的地方高多少米。 |
| `camera.riding` | 1 | 0, 100 | 原版程序里写死的 | 骑马时是多少米，不算马。 |
| `camera.riding_by_size` | 1.35 | 0, 100 | 原版程序里写死的 | 普通大小的马再加多少米。 |
| `camera.sensitivity` | 0.5 | 0, 1 | 原版 `rgl_config.ini` 里的 `fMouseSensitivity` | 任务里鼠标转视线的快慢，从 0 到 1。 |
| `camera.zooms` | 5.83 | 0, 1000 | 原版程序里写死的 | 一秒能在两者之间来回几次。 |

<a id="fight"></a>
## `fight`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `fight.crush_through` | 2.4 | 0, 1000 | 原版 `module.ini` 里的 `crush_through_treshold` | 带 `itp_crush_through` 的武器，要比对方的格挡重多少倍才能打穿。 |
| `fight.extra_reduces` | 1 | 0, 1000 | 原版 `module.ini` 里的 `extra_penetration_factor_reduction` | 同样的武器，第二项再乘多少。 |
| `fight.extra_soak` | 1 | 0, 1000 | 原版 `module.ini` 里的 `extra_penetration_factor_soak` | 武器带 `itp_extra_penetration` 时，第一项再乘多少。 |
| `fight.fist` | 2 | 0, 1000 | 原版程序里写死的 | 拳头的伤害是多少点。 |
| `fight.fist_by_strength` | 0.3 | 0, 1000 | 原版程序里写死的 | 力量每一点给拳头再加多少点。 |
| `fight.friend_from` | 0.45 | 0, 1 | 原版 `rgl_config.ini` 里的 `fMinActionProgressForAllyCollision` | 一次出手过了多少以后会被自己人挡住。自己人不受伤。 |
| `fight.friend_until` | 0.6 | 0, 1 | 原版 `rgl_config.ini` 里的 `fMaxActionProgressForAllyCollision` | 过了多少以后不再被自己人挡住。 |
| `fight.from` | 0.2 | 0, 1 | 原版程序里写死的 | 侧面和从上的挥击过了多少以后才能打中。直刺从一开始就能。 |
| `fight.interrupts` | 3 | 0, 1000 | 原版 `module.ini` 里的 `damage_interrupt_attack_threshold` | 受到多少伤害起，正在出的手会停。打出的伤害不到这么多时，武器会弹开。 |
| `fight.interrupts_online` | 1 | 0, 1000 | 原版 `module.ini` 里的 `damage_interrupt_attack_threshold_mp` | 联机时是多少。 |
| `fight.kick` | 0.35 | 0, 1000 | 原版程序里写死的 | 踢一脚打多少，不算护甲：力量加 10 以后，每一点是多少。 |
| `fight.kick_again` | 1.8 | 0, 60 | 原版 `rgl_config.ini` 里的 `fKickCooldown` | 从踢出一脚开始，隔多少秒才能再踢或再跳。 |
| `fight.kick_range` | 0.16 | 0, 10 | 原版 `rgl_config.ini` 里的 `fKickRange` | 离踢的人身前 0.6 米处多近会被踢中：距离的平方。 |
| `fight.not_in_the_air` | 0 | 0, 1 | 原版 `module.ini` 里的 `disable_attack_while_jumping` | 写 1 时，脚离地不能举起武器。 |
| `fight.power_strike` | 0.08 | 0, 10 | 原版 `skills.txt` 里的 `skl_power_strike` | 强击每一级让近战伤害多几成。 |
| `fight.proficiency` | 0.0015 | 0, 100 | 原版程序里写死的 | 熟练度每一点再加几成。 |
| `fight.prop_by_bonus` | 1.1 | 0, 1000 | 原版 `rgl_config.ini` 里的 `fBonusDamageToPropsFactor` | 带 `itp_bonus_against_shield` 的武器打场景物件，伤害乘多少。 |
| `fight.prop_by_missile` | 0.1 | 0, 1000 | 原版 `rgl_config.ini` 里的 `fRangedDamageToPropsFactor` | 射出和投出的东西打在场景物件上，伤害乘多少。 |
| `fight.prop_from` | 0.4 | 0, 1 | 原版 `rgl_config.ini` 里的 `fMinActionProgressForPropCollisionSwingLeft` | 一次挥击过了多少以后才能打中物件。 |
| `fight.prop_until` | 0.8 | 0, 1 | 原版 `rgl_config.ini` 里的 `fMaxActionProgressForPropCollisionSwingLeft` | 过了多少以后不再打中物件。 |
| `fight.prop_until_over` | 0.75 | 0, 1 | 原版 `rgl_config.ini` 里的 `fMaxActionProgressForPropCollisionOverswing` | 从上往下劈时，过了多少以后不再打中物件。 |
| `fight.reduces_blunt` | 0.75 | 0, 1000 | 原版 `module.ini` 里的 `armor_reduction_factor_against_blunt` | 钝伤减去百分之几。 |
| `fight.reduces_cut` | 1 | 0, 1000 | 原版 `module.ini` 里的 `armor_reduction_factor_against_cut` | 每点护甲再把剩下的砍伤减去百分之几。 |
| `fight.reduces_pierce` | 0.5 | 0, 1000 | 原版 `module.ini` 里的 `armor_reduction_factor_against_pierce` | 刺伤减去百分之几。 |
| `fight.soak_blunt` | 0.5 | 0, 1000 | 原版 `module.ini` 里的 `armor_soak_factor_against_blunt` | 钝伤扣掉护甲的多少。 |
| `fight.soak_cut` | 0.8 | 0, 1000 | 原版 `module.ini` 里的 `armor_soak_factor_against_cut` | 护甲的多少直接从砍伤里扣掉。 |
| `fight.soak_pierce` | 0.65 | 0, 1000 | 原版 `module.ini` 里的 `armor_soak_factor_against_pierce` | 刺伤扣掉护甲的多少。 |
| `fight.speed_power` | 2 | 1, 2 | 原版 `module.ini` 里的 `melee_damage_speed_power` | 近战伤害按两边相遇速度的几次方变。 |
| `fight.strength` | 0.2 | 0, 100 | 原版程序里写死的 | 每点力量加多少点伤害。 |
| `fight.thick` | 0.1 | 0, 1 | 原版程序里写死的 | 武器中线往外多少米也算碰到。 |
| `fight.unskilled` | 0.85 | 0, 100 | 原版程序里写死的 | 熟练度是 0 时，伤害还剩几成。 |
| `fight.until` | 0.9 | 0, 1 | 原版程序里写死的 | 任何一次出手过了多少以后不再打中。 |

<a id="horse"></a>
## `horse`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `horse.charge` | 1 | 0, 1000 | 原版 `module.ini` 里的 `horse_charge_damage_multiplier` | 马撞人的伤害乘多少。 |
| `horse.couched` | 0.65 | 0, 1000 | 原版 `module.ini` 里的 `couched_lance_damage_multiplier` | 夹枪冲刺的伤害乘多少。 |
| `horse.jumps_again` | 4 | 0, 60 | 原版 `rgl_config.ini` 里的 `fHorseJumpCooldown` | 马起跳以后过多少秒才能再跳。 |
| `horse.rears` | 1 | 0, 1 | 原版 `module.ini` 里的 `horses_rear_with_attack` | 写 1 时，马撞上长杆武器的刺会立起来。 |
| `horse.runs_down` | 3.5 | 0, 1000 | 原版 `rgl_config.ini` 里的 `fHorseBumpMinSpeed` | 马跑到每秒多少米起会撞人，不再把人挤开。 |
| `horse.stopped_by` | 1.3 | 0, 100 | 原版 `rgl_config.ini` 里的 `fLancePikeEffectMinLength` | 这样的武器至少多少米长。 |
| `horse.stopped_from` | 3 | 0, 1000 | 原版 `module.ini` 里的 `lance_pike_effect_speed` | 马跑到每秒多少米起，撞上长杆武器的刺会立起来停下。 |

<a id="lamps"></a>
## `lamps`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `lamps.brightest` | 0 | 0, 100 | 引擎自己定的 | 一盏灯最多把表面照多亮，1 是白。它让火边的木头和铁不会照成一片白。超过一半以后，越亮就压得越多。0 是不限。 |
| `lamps.fires` | 0 | 0, 4 | 引擎自己定的 | 场景里没有配灯的火有多亮。0 是不照亮周围，和原版一样；1 是火焰有多大就有多亮。 |
| `lamps.hidden` | 1 | 0, 4 | 引擎自己定的 | 放在没有火的地方的灯有多亮。场景用它们把屋子照亮，它们不投影。 |
| `lamps.shadow_size` | 512 | 128, 2048 | 引擎自己定的 | 灯的影子有多细：每盏灯有六张影子图，这是每张的边长。 |
| `lamps.shadows` | 0 | 0, 8 | 引擎自己定的 | 几盏灯能投影。照亮画面最多的几盏优先。 |

<a id="level"></a>
## `level`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `level.10` | 13010 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.11` | 16161 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.12` | 19806 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.13` | 24007 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.14` | 28832 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.15` | 34362 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.16` | 40682 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.17` | 47892 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.18` | 56103 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.19` | 65441 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.2` | 600 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.20` | 77233 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.21` | 90809 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.22` | 106425 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.23` | 124371 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.24` | 144981 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.25` | 168636 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.26` | 195769 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.27` | 226879 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.28` | 262533 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.29` | 303381 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.3` | 1360 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.30` | 350164 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.31` | 412091 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.32` | 484440 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.33` | 568947 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.34` | 667638 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.35` | 782877 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.36` | 917424 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.37` | 1074494 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.38` | 1257843 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.39` | 1471851 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.4` | 2296 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.40` | 1721626 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.41` | 2070551 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.42` | 2489361 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.43` | 2992033 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.44` | 3595340 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.45` | 4319408 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.46` | 5188389 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.47` | 6231267 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.48` | 7482821 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.49` | 8984785 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.5` | 3426 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.50` | 11236531 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.51` | 14051314 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.52` | 17569892 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.53` | 21968216 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.54` | 27466220 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.55` | 34338824 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.56` | 42929680 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.57` | 53668348 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.58` | 67091784 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.59` | 83871184 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.6` | 4768 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.60` | 160204608 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.61` | 320304608 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.62` | 644046016 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.63` | 2050460032 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.7` | 6345 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.8` | 8179 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |
| `level.9` | 10297 | 0, 1000000000000000 | 原版程序里写死的 | 升到这一级要多少经验。 |

<a id="map"></a>
## `map`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `map.above` | 1 | 0, 100 | 原版程序里写死的 | 镜头看着它跟的队伍上面多少个单位高的地方。 |
| `map.battle_falls` | 3 | 0, 1000 | 原版程序里写死的 | 这种战斗里一次打击打倒人的机会，等于这个数除以“15 加上四分之三的等级”，英雄再加 10。 |
| `map.battle_first` | 0.1 | 0, 1000 | 原版程序里写死的 | 别人之间的战斗开始后几小时打第一轮。 |
| `map.battle_round` | 0.36 | 0.01, 1000 | 原版程序里写死的 | 以后两轮之间最少隔几小时。 |
| `map.battle_round_varies` | 0.36 | 0, 1000 | 原版程序里写死的 | 最多再多几小时。 |
| `map.begins` | 6 | 0, 24 | 原版程序里写死的 | 战役从一天的几点开始。 |
| `map.count` | 13.2 | 0, 1000 | 量出来的，还没有换成规则 | 队伍旁边的人数有多大，按离眼睛一个单位算。 |
| `map.dawn` | 4 | 0, 24 | 原版 `module_config.ini` 里的 `fDayStartHour` | 夜晚几点结束。 |
| `map.distance` | 175 | 1, 10000 | 原版 `module.ini` 里的 `map_max_distance` | 拉到最远时是多少。 |
| `map.dusk` | 20 | 0, 24 | 原版 `module_config.ini` 里的 `fDayEndHour` | 夜晚几点开始。 |
| `map.east` | 180 | -100000, 100000 | 原版 `module.ini` 里的 `map_max_x` | 镜头最东能到哪里。 |
| `map.far` | 300 | 1, 10000 | 原版程序里写死的 | 从眼睛起，画到多少个单位远。 |
| `map.first_distance` | 5 | 0.01, 10000 | 原版程序里写死的 | 一开始是多少。 |
| `map.fov` | 40 | 5, 150 | 原版程序里写死的 | 画面从下到上看到多少度。 |
| `map.gait` | 2.3 | 0, 100 | 原版程序里写死的 | 走路的图标每秒迈几轮步子。 |
| `map.ground.bridge` | 1 | 0, 10 | 原版程序里写死的 | 在桥上是几成速度。 |
| `map.ground.desert` | 1 | 0, 10 | 原版程序里写死的 | 在沙漠上是几成速度。 |
| `map.ground.desert_forest` | 0.7 | 0, 10 | 原版程序里写死的 | 在沙漠里的树林上是几成速度。 |
| `map.ground.forest` | 0.7 | 0, 10 | 原版程序里写死的 | 在树林上是几成速度。 |
| `map.ground.mountain_forest` | 0 | 0, 10 | 还没有照原版核对 | 在山林上是几成速度。0 是走不进去。 |
| `map.ground.plain` | 1 | 0, 10 | 原版程序里写死的 | 在平原上是几成速度。 |
| `map.ground.snow` | 1 | 0, 10 | 原版程序里写死的 | 在雪地上是几成速度。 |
| `map.ground.snow_forest` | 0.7 | 0, 10 | 原版程序里写死的 | 在雪地里的树林上是几成速度。 |
| `map.ground.steppe` | 1 | 0, 10 | 原版程序里写死的 | 在草原上是几成速度。 |
| `map.ground.steppe_forest` | 0.7 | 0, 10 | 原版程序里写死的 | 在草原上的树林上是几成速度。 |
| `map.ground_reach` | 10 | 0.1, 1000 | 原版程序里写死的 | 地面的一张贴图铺多少个单位。 |
| `map.hours_by_second` | 0.25 | 0.001, 100 | 原版 `module.ini` 里的 `time_multiplier` | 大地图上一秒过几个小时。 |
| `map.hurry` | 10 | 1, 100 | 原版程序里写死的 | 同时按住空格和 Ctrl 时，时间快几倍。 |
| `map.name` | 0.78 | 0, 10 | 量出来的，还没有换成规则 | 村庄的名称有多大，按镜头和它一样远时算。 |
| `map.name_large` | 1.6 | 0, 10 | 量出来的，还没有换成规则 | 带 `pf_label_large` 的，例如城镇。 |
| `map.name_medium` | 1.17 | 0, 10 | 量出来的，还没有换成规则 | 带 `pf_label_medium` 的，例如城堡。 |
| `map.name_near` | 16 | 0, 1000 | 量出来的，还没有换成规则 | 镜头离得越远，名称越大。算的时候多加这么多个单位，近处才不会太小。 |
| `map.nearest` | 3.5 | 0.01, 1000 | 原版 `module_config.ini` 里的 `fMapCameraMinZoom` | 镜头拉到最近时，眼睛离它看着的地方多少个单位。 |
| `map.north` | 145 | -100000, 100000 | 原版 `module.ini` 里的 `map_max_y` | 镜头最北能到哪里。 |
| `map.push` | 0.1 | 0, 10 | 原版程序里写死的 | 指针贴着窗口边缘还往外推，每推一个像素，镜头转多少或拉近拉远多少。 |
| `map.reach` | 0.3 | 0, 100 | 原版程序里写死的 | 指针离队伍多近时算指着它，按地图的单位。 |
| `map.reach_town` | 0.6 | 0, 100 | 原版程序里写死的 | 指着城镇、城堡、村庄这类不会动的地方时，要多近。 |
| `map.river_direction` | 140 | -360, 360 | 原版 `module.ini` 里的 `map_river_direction` | 河面的贴图转多少度。 |
| `map.river_speed_x` | 0.01 | -10, 10 | 原版 `module.ini` 里的 `map_river_speed_x` | 它每秒沿自己的宽移动多少，按自己的大小算。 |
| `map.river_speed_y` | -0.01 | -10, 10 | 原版 `module.ini` 里的 `map_river_speed_y` | 沿自己的高移动多少。 |
| `map.sea_direction` | -40 | -360, 360 | 原版 `module.ini` 里的 `map_sea_direction` | 浪花的贴图转多少度。 |
| `map.sea_rotation` | 300 | -360, 360 | 原版 `module.ini` 里的 `map_sea_wave_rotation` | 海浪转多少度。海浪绕着地图中心排一圈，首尾相接的地方有一道缝。 |
| `map.sea_speed_x` | 0.02 | -10, 10 | 原版 `module.ini` 里的 `map_sea_speed_x` | 它每秒沿自己的宽移动多少，按自己的大小算。 |
| `map.sea_speed_y` | -0.02 | -10, 10 | 原版 `module.ini` 里的 `map_sea_speed_y` | 沿自己的高移动多少。 |
| `map.sight` | 6.5 | 0.1, 1000 | 原版 `module.ini` 里的 `seeing_range` | 队伍能看多远，按地图的单位。 |
| `map.sight_night` | 0.5 | 0.01, 10 | 原版程序里写死的 | 夜里能看到白天的几成远。 |
| `map.sight_spotting` | 0.1 | 0, 1 | 原版 `skills.txt` 里的 `skl_spotting` | 侦察每一级多看多少。 |
| `map.slide` | 10 | 0, 10000 | 原版程序里写死的 | 用 W、A、S、D 移动镜头的快慢：离得越远移得越快，算的时候多加这么多个单位。 |
| `map.south` | -145 | -100000, 100000 | 原版 `module.ini` 里的 `map_min_y` | 镜头最南能到哪里。 |
| `map.speed` | 2.6 | 0.01, 100 | 原版程序里写死的 | 队伍在大地图上走多快。和人数、骑术等的关系见[大地图](map.md#speed)。 |
| `map.speed_load` | 0.007 | 0, 10 | 原版程序里写死的 | 队伍里每个人每多背一千克货物慢多少。 |
| `map.speed_night` | 0.6 | 0.01, 10 | 原版程序里写死的 | 夜里的速度是白天的几成。 |
| `map.speed_pathfinding` | 0.03 | 0, 1 | 原版 `skills.txt` 里的 `skl_pathfinding` | 向导每一级快多少。 |
| `map.speed_ship` | 15 | 0.01, 1000 | 原版程序里写死的 | 船一小时走多远。 |
| `map.sun_moves` | 1 | 0, 1 | 原版 `module_config.ini` 里的 `bMapSunMoves` | 1 是太阳跟着钟点走，0 是一直在东北边。 |
| `map.tilt` | 0.23 | 0, 1.5707963267948966 | 原版程序里写死的 | 镜头向下看多少弧度，还要加上下一项。 |
| `map.tilt_by_distance` | 0.014 | 0, 10 | 原版程序里写死的 | 离得每远一个单位再加多少弧度。 |
| `map.tilt_least` | 0.1 | 0, 1.5707963267948966 | 原版 `module.ini` 里的 `map_min_elevation` | 镜头至少向下看多少，单位是弧度。 |
| `map.tilt_most` | 1.5707963267948966 | 0, 1.5707963267948966 | 原版 `module.ini` 里的 `map_max_elevation` | 最多向下看多少，这个数是正上方往下。 |
| `map.tree_kinds` | 17 | 0, 26 | 原版 `module.ini` 里的 `map_tree_types` | 从 `map_tree_a` 起用几种树。 |
| `map.tree_kinds_desert` | 4 | 0, 26 | 原版 `module.ini` 里的 `map_desert_tree_types` | 从 `desert_tree_a` 起用几种。 |
| `map.tree_kinds_snow` | 3 | 0, 26 | 原版 `module.ini` 里的 `map_snow_tree_types` | 从 `snow_tree_a` 起用几种。 |
| `map.tree_kinds_steppe` | 5 | 0, 26 | 原版 `module.ini` 里的 `map_steppe_tree_types` | 从 `steppe_tree_a` 起用几种。 |
| `map.tree_size` | 1 | 0.01, 100 | 原版程序里写死的 | 一棵树有多大，和它的网格相比。 |
| `map.trees` | 1 | 0, 20 | 原版程序里写死的 | 树林的每个三角形上有几棵树。 |
| `map.turn` | 0.2217 | 0, 10 | 原版程序里写死的 | 按住右键往旁边拖，指针每走一个像素，镜头转多少。 |
| `map.turn_keys` | 1.1 | 0, 100 | 原版程序里写死的 | 按住小键盘的 1 或 3 时转多少。 |
| `map.west` | -180 | -100000, 100000 | 原版 `module.ini` 里的 `map_min_x` | 镜头最西能到哪里。 |
| `map.wheel` | 0.2 | 0, 0.9 | 原版程序里写死的 | 滚轮滚一下，镜头拉近或拉远自己距离的几分之几。 |

<a id="party"></a>
## `party`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `party.companions` | 20 | 0, 1000000 | 原版 `module.ini` 里的 `base_companion_limit` | 模组没有脚本给出部队上限时，不算魅力和统御，玩家的部队能有多少人。 |
| `party.companions_by_leadership` | 3 | 0, 1000000 | 原版 `module.ini` 里的 `skill_leadership_bonus` | 统御每一级加多少人。 |
| `party.join` | 2 | 0, 1000000 | 原版程序里写死的 | 在这几份工资之外再加多少。 |
| `party.join_wages` | 5 | 0, 1000000 | 原版程序里写死的 | 模组没有脚本给出价钱时，雇一个人要付几份工资。 |
| `party.prisoner_price` | 20 | 0, 1000000 | 原版程序里写死的 | 模组没有脚本给出价钱时，一个俘虏卖多少钱。 |
| `party.prisoners_by_skill` | 5 | 0, 1000000 | 原版 `module.ini` 里的 `skill_prisoner_management_bonus` | 模组没有脚本给出俘虏上限时，俘虏管理每一级能带多少俘虏。 |
| `party.wage` | 25 | 0, 1000000 | 原版程序里写死的 | 模组没有脚本给出工资时，士兵不算等级的工资。英雄不拿工资。 |
| `party.wage_by_level` | 20 | 1, 1000000 | 原版程序里写死的 | 工资再加上等级的平方除以这个数。 |

<a id="picture"></a>
## `picture`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `picture.borderless` | 关 |  | 原版程序里写死的 | 铺满屏幕时用没有边框的窗口，屏幕本身不变，切到别的程序更快。关掉时，屏幕换成 `picture.width` 和 `picture.height` 的分辨率。 |
| `picture.character_detail` | 0.5 | 0, 1 | 原版 `rgl_config.txt` 里的 `character_detail` | 远处的人、马、物件和其他带简化模型的东西有多精细。每一级简化模型开始的距离，1 比 0 远三成。 |
| `picture.height` | 0 | 0, 16384 | 原版程序里写死的 | 和 `picture.width` 配成一对的高。 |
| `picture.performance` | 2 | 0, 2 | 引擎自己定的 | 窗口里显示多少运行情况：0 不显示，1 只有每秒多少帧，2 再加上时间和内存花在哪里。按 Ctrl+F10 换下一种。 |
| `picture.rate` | 90 | 0, 1000 | 原版程序里写死的 | 每秒最多多少帧，0 是能画多少画多少。开着 `picture.vsync` 时由屏幕决定。 |
| `picture.shows` | 0 | 0, 7 | 引擎自己定的 | 看什么：0 画面，1 远近，2 表面朝哪边，3 怎样移动，4 能投影的灯照出的光，5 太阳照得到的地方，6 四周的光有多少照进来，7 灯照得到的地方。 |
| `picture.vsync` | 关 |  | 原版程序里写死的 | 每张画面都等屏幕刷新再换，画面不会撕裂。每秒多少帧就由屏幕决定。 |
| `picture.width` | 0 | 0, 16384 | 原版程序里写死的 | 游戏独占屏幕时，屏幕宽多少像素。这里或者高是 0 时，宽和高都照桌面的。 |
| `picture.windowed` | 开 |  | 原版程序里写死的 | 在窗口里运行，关掉就铺满整个屏幕。按 Alt+Enter 也能切换。 |

<a id="proficiency_costs"></a>
## `proficiency_costs`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `proficiency_costs.100` | 3 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.125` | 4 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.150` | 6 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.20` | 1 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.200` | 11 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.250` | 20 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.300` | 35 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.40` | 1 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.400` | 105 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.60` | 2 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.74` | 2 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |
| `proficiency_costs.75` | 2 | 0, 1000000 | 量出来的，还没有换成规则 | 熟练度到这么高时，再加一要几点武器点。两个数之间按直线取。 |

<a id="remaster"></a>
## `remaster`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `remaster.memory` | 1024 | 64, 16384 | 引擎自己定的 | 一个场景里，`remaster` 文件夹的贴图最多占多少 MB，读的时候算内存，读完算显存。超出时先缩小最大的，直到放得下。 |
| `remaster.on` | 开 |  | 引擎自己定的 | 用插件的 `remaster` 文件夹里的模型和贴图代替游戏的。 |
| `remaster.texture_size` | 2048 | 256, 4096 | 引擎自己定的 | `remaster` 文件夹里的贴图最长的一边，单位是像素。更大的在载入场景时缩小。 |

<a id="shadows"></a>
## `shadows`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `shadows.everybody` | 关 |  | 引擎自己定的 | 80 米以内的一切互相投影，人也投在人身上。影子更清晰，每张画面都重画。打开后代替原版的影子，大型战斗会慢很多。 |
| `shadows.people` | 开 |  | 原版 `rgl_config.txt` 里的 `enable_character_shadows` | 镜头附近的人和马在地面上有影子。 |
| `shadows.people_detail` | 0.5 | 0, 1 | 原版 `rgl_config.txt` 里的 `character_shadow_detail` | 人的影子有多精细，也决定多少人有影子：不超过 0.5 约 24 人，不超过 0.75 约 48 人，再高约 64 人。 |
| `shadows.people_rate` | 8 | 0, 30 | 原版 `rgl_config.ini` 里的 `fFakeCharacterShadowMinUpdateRate` | 一个人的影子每秒至少重画几次，不管多远。近处的每秒最多 25 次。 |
| `shadows.scene` | 开 |  | 原版 `rgl_config.txt` 里的 `enable_environment_shadows` | 房屋、植物和地面有影子。场景开始时画一次，之后才动的东西不在里面。 |
| `shadows.scene_size` | 1024 | 256, 8192 | 原版 `rgl_config.ini` 里的 `iShadowMapTextureSize` | 场景的影子有多细。整个场景用一张影子图，边长是这个数的两倍。改了以后，下一个场景起作用。 |

<a id="shot"></a>
## `shot`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `shot.as_firearm` | 0 | 0, 1 | 原版 `module.ini` 里的 `use_crossbow_as_firearm` | 写 1 时，弩和枪按另一组数散布，弩可以边走边装。 |
| `shot.friction` | 0.002 | 0, 1 | 原版 `module.ini` 里的 `air_friction_arrow` | 空气让箭慢下来多少，按速度的平方算。 |
| `shot.friction_bullet` | 0.002 | 0, 1 | 原版 `module.ini` 里的 `air_friction_bullet` | 对子弹是多少。 |
| `shot.lies` | 180 | 0, 86400 | 原版 `rgl_config.ini` 里的 `fMissileItemPruneTime` | 射出去的东西在打中的地方留多少秒。 |
| `shot.loads_in_parts` | 0 | 0, 1 | 原版 `module.ini` 里的 `use_phased_reload` | 写 1 时，单人游戏里装枪被打断以后，从断的地方接着装。 |
| `shot.penetrates` | 30 | 0, 10000 | 原版 `module.ini` 里的 `shield_penetration_offset` | 盾没有抗性时，多少点伤害能射穿它。 |
| `shot.penetrates_by_shield` | 3 | 0, 10000 | 原版 `module.ini` 里的 `shield_penetration_factor` | 盾的抗性每一点再加多少。 |
| `shot.pistol_at_once` | 0 | 0, 1 | 原版 `module.ini` 里的 `shorter_pistol_aiming` | 写 1 时，手枪举起来以后和弩一样很快就能开火。 |
| `shot.power_draw` | 0.14 | 0, 10 | 原版 `skills.txt` 里的 `skl_power_draw` | 强弓每一级让弓的伤害多几成。 |
| `shot.power_throw` | 0.1 | 0, 10 | 原版 `skills.txt` 里的 `skl_power_throw` | 强掷每一级让投掷的伤害多几成。 |
| `shot.speed_power` | 1.9 | 1, 2 | 原版 `module.ini` 里的 `missile_damage_speed_power` | 箭矢的伤害按剩下的速度的几次方变。 |

<a id="text"></a>
## `text`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `text.messages` | 100 | 1, 200 | 原版 `module.ini` 里的 `maximum_number_of_notification_messages` | 屏幕左侧同时显示多少条消息。超出时，最早的几条立刻消失。 |

<a id="trade"></a>
## `trade`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `trade.margin` | 1.25 | 0, 1000 | 原版程序里写死的 | 模组没有脚本给出价钱时，商人在物品价值上加几成。 |
| `trade.margin_by_skill` | 0.06 | 0, 1 | 原版程序里写死的 | 交易技能每一级让这个加价少几成。 |
| `trade.margin_disliked` | 3 | 0, 1000 | 原版程序里写死的 | 阵营对玩家的恶感到顶时，再加上加价的几倍。 |
| `trade.margin_goods` | 0.25 | 0, 1000 | 原版程序里写死的 | 货物和食物改用这个加价。 |
| `trade.margin_goods_by_skill` | 0.01 | 0, 1 | 原版程序里写死的 | 交易技能每一级从货物的加价里减去多少。 |
| `trade.margin_liked` | 0.5 | 0, 1 | 原版程序里写死的 | 阵营对玩家的好感到顶时，加价减去几成。 |
| `trade.margin_selling` | 1.9 | 0, 1000 | 原版程序里写死的 | 玩家卖东西时，这个加价是几倍。 |

<a id="troop"></a>
## `troop`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `troop.attribute_by_skill` | 3 | 1, 1000 | 原版 `ui.csv` 里的 `ui_explanation_strength` | 用技能点加技能时，每一级要有几点对应的属性。 |
| `troop.attributes_by_level` | 1 | 0, 1000 | 原版 `module.ini` 里的 `attribute_points_per_level` | 英雄每升一级得几点属性点。 |
| `troop.baggage` | 30 | 0, 1000 | 原版程序里写死的 | 没有技能时随身能放多少格物品。 |
| `troop.baggage_by_skill` | 6 | 0, 100 | 原版 `skills.txt` 里的 `skl_inventory_management` | 物品管理每一级加多少格。 |
| `troop.baggage_of_soldiers` | 90 | 0, 1000 | 原版程序里写死的 | 不是英雄的兵种随身能放多少格物品。 |
| `troop.experience` | 100 | 1, 1000000 | 引擎自己定的 | 所有等级要的经验一起按百分之多少算。 |
| `troop.experience_of_heroes` | 2 | 0, 1000 | 原版 `module.ini` 里的 `hero_xp_multiplier` | 其他英雄的乘多少。 |
| `troop.experience_of_player` | 2 | 1, 10 | 原版 `module.ini` 里的 `player_xp_multiplier` | 玩家打倒敌人得到的经验乘多少。 |
| `troop.experience_of_soldiers` | 3 | 0, 1000 | 原版 `module.ini` 里的 `regulars_xp_multiplier` | 普通士兵的乘多少。 |
| `troop.first_attributes` | 4 | 0, 1000 | 原版程序里写死的 | 新人物有几点属性点。技能点和他的智力一样多。 |
| `troop.first_proficiencies` | 10 | 0, 1000 | 原版程序里写死的 | 新人物有几点武器点。 |
| `troop.gold_teaches_least` | 75 | 0, 10000 | 还没有照原版核对 | `add_gold_as_xp` 至少把百分之多少的钱换成经验。 |
| `troop.gold_teaches_most` | 114 | 0, 10000 | 还没有照原版核对 | 最多换百分之多少。 |
| `troop.health` | 35 | 1, 10000 | 原版程序里写死的 | 没有任何力量和技能时的生命值。每点力量加一。 |
| `troop.health_by_ironflesh` | 2 | 0, 1000 | 原版 `skills.txt` 里的 `skl_ironflesh` | 铁骨每一级加多少生命值。 |
| `troop.proficiencies_by_agility` | 5 | 0, 1000 | 原版 `ui.csv` 里的 `ui_explanation_agility` | 用属性点加一点敏捷，另外得几点武器点。 |
| `troop.proficiencies_by_level` | 10 | 0, 1000 | 原版 `module.ini` 里的 `weapon_points_per_level` | 得几点熟练度。 |
| `troop.proficiency` | 60 | 0, 1000 | 原版 `skills.txt` 里的 `skl_weapon_master` | 没有武器掌握时，熟练度最高能升到多少。 |
| `troop.proficiency_by_skill` | 40 | 0, 1000 | 原版 `skills.txt` 里的 `skl_weapon_master` | 武器掌握每一级加多少。 |
| `troop.skills_by_intelligence` | 1 | 0, 1000 | 原版 `ui.csv` 里的 `ui_explanation_intelligence` | 用属性点加一点智力，另外得几点技能点。 |
| `troop.skills_by_level` | 1 | 0, 1000 | 原版 `module.ini` 里的 `skill_points_per_level` | 得几点技能点。 |
| `troop.wounded_hero` | 15 | 0, 100 | 原版 `module.ini` 里的 `hero_wounded_treshold` | 同伴和领主的生命低于百分之多少算受伤。 |
| `troop.wounded_player` | 5 | 0, 100 | 原版 `module.ini` 里的 `player_wounded_treshold` | 玩家低于百分之多少算受伤。 |

<a id="walk"></a>
## `walk`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `walk.ahead` | 0.3 | 0, 10 | 原版程序里写死的 | 迎面的墙在离身体中间多少米处把他挡住，按身高 1.8 米算。人更高时按比例变大，下面三个也是。 |
| `walk.brakes` | 关 |  | 引擎自己定的 | 快到墙时先慢下来。不开时一直走到被墙挡住。 |
| `walk.climbs` | 0.7 | 0.1, 1 | 原版程序里写死的 | 上台阶时以及之后的一会儿，还有多少速度。在斜坡上，沿坡面每走一米升高多少米，就慢掉 0.8 倍那么多。写 1 时两样都不影响。 |
| `walk.first` | 0.833 | 0.1, 1 | 原版程序里写死的 | 上路头两秒只有多少速度，1 是全部。之后再用一秒加到全部。写 1 就是一开始便用全部速度。 |
| `walk.gains` | 7.33 | 0.1, 1000 | 原版程序里写死的 | 加速有多快：每秒快多少米每秒。这是敏捷 5、身上没有东西的人。动画图给速度写了 `change` 时按图里的。 |
| `walk.head` | 1.75 | 0.1, 10 | 原版程序里写死的 | 头顶离地多少米以内不能有东西挡着。 |
| `walk.loses` | 7.33 | 0.1, 1000 | 原版程序里写死的 | 减速有多快，写法同上。 |
| `walk.side` | 0.3 | 0.01, 10 | 原版程序里写死的 | 身体中间往两边各要多少米的空。 |
| `walk.steepest` | 66.4 | 0, 89 | 引擎自己定的 | 能上多少度的坡。 |
| `walk.step` | 0.52 | 0, 10 | 引擎自己定的 | 一级台阶最高多少米能上去。 |
| `walk.turn_gains` | 0 | 0, 1000 | 引擎自己定的 | 转身加快和放慢有多快：每秒变多少弧度每秒。写 0 就是立刻变。 |
| `walk.turns` | 4.8 | 0, 1000 | 原版程序里写死的 | 转身最快每秒多少弧度。动画图写了 `turns` 时按图里的。 |
