"""Zuordnungen, die sich nicht aus gleichen Prüfsummen ergeben. Schlüssel: Stufe vor dem Sprung (siehe STUFEN).

"alt neu" benennt um, "+ alt neu" legt eine Kopie an.
"""

HAND = {
    0: """
blocks/command_block blocks/command_block_side
+ blocks/command_block blocks/command_block_front
+ blocks/command_block blocks/command_block_back
+ blocks/command_block blocks/command_block_conditional
items/boat items/oak_boat
entity/arrow entity/projectiles/arrow
""",
    1: "entity/shulker/endergolem entity/shulker/shulker_purple",
    2: """
+ blocks/sandstone_top gui/advancements/backgrounds/adventure
+ blocks/farmland_dry gui/advancements/backgrounds/husbandry
+ blocks/end_stone gui/advancements/backgrounds/end
""",
    3: """
blocks/observer_back_lit block/observer_back_on
blocks/observer_top block/observer_top
blocks/shulker_top_purple block/purple_shulker_box
+ blocks/shulker_top_purple block/shulker_box
+ entity/shulker/shulker_purple entity/shulker/shulker
entity/bed/silver entity/bed/light_gray
items/fish_cod_raw item/cod
items/fish_salmon_raw item/salmon
items/fish_clownfish_raw item/tropical_fish
items/fish_pufferfish_raw item/pufferfish
items/fish_cod_cooked item/cooked_cod
items/fish_salmon_cooked item/cooked_salmon
items/iron_nugget item/iron_nugget
items/potion_bottle_empty item/glass_bottle
items/potion_bottle_drinkable item/potion
blocks/leaves_birch block/birch_leaves
blocks/leaves_big_oak block/dark_oak_leaves
blocks/leaves_oak block/oak_leaves
blocks/water_still block/water_still
blocks/water_flow block/water_flow
blocks/water_overlay block/water_overlay
+ blocks/trapdoor block/acacia_trapdoor
+ blocks/trapdoor block/birch_trapdoor
+ blocks/trapdoor block/dark_oak_trapdoor
+ blocks/trapdoor block/jungle_trapdoor
+ blocks/trapdoor block/spruce_trapdoor
""",
    4: """
block/stone_slab_side block/smooth_stone_slab_side
block/stone_slab_top block/smooth_stone
entity/cow/mooshroom entity/cow/red_mooshroom
item/cactus_green item/green_dye
item/dandelion_yellow item/yellow_dye
item/rose_red item/red_dye
item/sign item/oak_sign
entity/sign entity/signs/oak
""",
    5: "entity/iron_golem entity/iron_golem/iron_golem",
    11: """
entity/steve entity/player/wide/steve
entity/alex entity/player/slim/alex
""",
    12: "+ misc/enchanted_item_glint misc/enchanted_glint_entity",
    13: """
entity/decorated_pot/pottery_pattern_arms_up entity/decorated_pot/arms_up_pottery_pattern
entity/decorated_pot/pottery_pattern_prize entity/decorated_pot/prize_pottery_pattern
entity/decorated_pot/pottery_pattern_skull entity/decorated_pot/skull_pottery_pattern
item/pottery_shard_arms_up item/arms_up_pottery_sherd
item/pottery_shard_prize item/prize_pottery_sherd
item/pottery_shard_skull item/skull_pottery_sherd
""",
    20: """
entity/cow/cow entity/cow/temperate_cow
entity/pig/pig entity/pig/temperate_pig
entity/chicken entity/chicken/temperate_chicken
entity/pig/pig_saddle entity/equipment/pig_saddle/saddle
entity/strider/strider_saddle entity/equipment/strider_saddle/saddle
entity/sheep/sheep_fur entity/sheep/sheep_wool
""",
    27: "+ gui/sprites/widget/button_disabled gui/sprites/widget/realms_button_disabled",
    28: "gui/sprites/friends/loading gui/sprites/widget/loading",
}

# Diese Dateien bekommen keinen Nachfolger, auch wenn die Prüfsumme einen nahelegt.
AUSNAHMEN = {"gui/sprites/pause_menu/social_interactions", "gui/sprites/friends/button", "gui/sprites/friends/button_highlighted"}
NICHT_KOPIEREN = {"block/icicle_top", "blocks/frosted_ice_0"}

# Teile von Sammelbildern, die es erst ab einer späteren Stufe gab. Schlüssel: regulärer Ausdruck auf den Namen des Teils.
AB = {
    r"mob_effect/(glowing|levitation|luck|unluck|health_boost)": 1,
    r"mob_effect/(slow_falling|conduit_power|dolphins_grace)": 4,
    r"particle/(glitter_\d|damage)": 1,
    r"particle/(bubble_pop_\d|nautilus)": 4,
    r"gui/sprites/hud/(hotbar_offhand_|crosshair_attack|hotbar_attack|effect_background).*": 1,
    r"gui/sprites/hud/heart/frozen.*": 9,
    r"gui/sprites/container/brewing_stand/fuel_length": 1,
    r"gui/sprites/container/horse/llama_armor_slot": 2,
    r"gui/sprites/container/inventory/effect_background_small": 10,
    r"gui/sprites/statistics/item_(picked_up|dropped)": 1,
    r"map/decorations/(\w+_village|jungle_temple|swamp_hut)": 15,
}

# Diese Meldungen zieht das Spiel seit 1.20.2 in die Breite. Ohne Zusatzdatei verzerrt es dabei Rand und Zeichen.
META = {
    "gui/sprites/toast/system": '{"gui":{"scaling":{"type":"nine_slice","width":160,"height":32,"border":'
                                '{"left":17,"top":27,"right":4,"bottom":4}}}}',
    "gui/sprites/toast/tutorial": '{"gui":{"scaling":{"type":"nine_slice","width":160,"height":32,"border":3}}}',
}

# Zwei Bettbilder teilen sich alle Farben. Mojang holt sie nur aus dem schwarzen Bett, für den Rückweg
# müssen sie in jedes. Schwarz steht deshalb vorn, die anderen Farben springen ein, wenn es fehlt.
GETEILT = {"block/bed_down", "block/bed_head_north"}
BETT = """
<entity/bed/%s
>block/bed_down 16 16
|28 28 16 16 64 64 0 0 2
|28 6 16 16 64 64 0 0 2
>block/bed_head_north 16 16
|6 0 16 6 64 64 0 7 2
|53 21 3 3 64 64 0 13 -
|56 21 3 3 64 64 3 13 -
|59 9 3 3 64 64 10 13 -
|50 9 3 3 64 64 13 13 -
"""
BETTFARBEN = "black blue brown cyan gray green light_blue light_gray lime magenta orange pink purple red white yellow".split()

# Zuschnitte, die nicht in den Listen von Mojang stehen. Bei 2 lief es andersherum: 1.12 fasste sechs
# Bettbilder zu einem zusammen. Innenseiten der Beine stehen vor den äußeren, beim Zerlegen gilt die letzte Zeile.
MOND = ["full_moon", "waning_gibbous", "third_quarter", "waning_crescent", "new_moon", "waxing_crescent", "first_quarter",
        "waxing_gibbous"]
ZUSCHNITT = {
    2: """
<entity/bed/red
>blocks/bed_head_top 16 16
|6 6 16 16 64 64 0 0 3h
>blocks/bed_feet_top 16 16
|6 28 16 16 64 64 0 0 3h
>blocks/bed_head_end 16 16
|6 0 16 6 64 64 0 7 2
|56 21 3 3 64 64 0 13 h
|53 21 3 3 64 64 0 13 -
|59 9 3 3 64 64 13 13 h
|50 9 3 3 64 64 13 13 -
>blocks/bed_feet_end 16 16
|22 22 16 6 64 64 0 7 v
|56 3 3 3 64 64 0 13 h
|53 3 3 3 64 64 0 13 -
|59 15 3 3 64 64 13 13 h
|50 15 3 3 64 64 13 13 -
>blocks/bed_head_side 16 16
|0 6 6 16 64 64 0 7 3h
|22 6 6 16 64 64 0 7 1
|56 9 3 3 64 64 13 13 -
|56 6 3 3 64 64 13 13 -
|56 18 3 3 64 64 13 13 -
|59 21 3 3 64 64 13 13 h
|53 9 3 3 64 64 13 13 h
|50 21 3 3 64 64 13 13 -
>blocks/bed_feet_side 16 16
|0 28 6 16 64 64 0 7 3h
|22 28 6 16 64 64 0 7 1
|59 3 3 3 64 64 0 13 -
|56 0 3 3 64 64 0 13 -
|56 12 3 3 64 64 0 13 -
|56 15 3 3 64 64 0 13 h
|50 3 3 3 64 64 0 13 h
|53 15 3 3 64 64 0 13 -
""",
    19: """
<gui/sprites/container/horse/armor_slot
gui/sprites/container/slot/horse_armor 1 1 16 16 18 18
<gui/sprites/container/horse/llama_armor_slot
gui/sprites/container/slot/llama_armor 1 1 16 16 18 18
<gui/sprites/container/horse/saddle_slot
gui/sprites/container/slot/saddle 1 1 16 16 18 18
<gui/sprites/container/loom/banner_slot
gui/sprites/container/slot/banner 0 0 1 1 1 1
<gui/sprites/container/loom/dye_slot
gui/sprites/container/slot/dye 0 0 1 1 1 1
<gui/sprites/container/loom/pattern_slot
gui/sprites/container/slot/banner_pattern 0 0 1 1 1 1
""",
    24: "<environment/moon_phases\n" + "\n".join(
        f"environment/celestial/moon/{name} {i % 4} {i // 4} 1 1 4 2" for i, name in enumerate(MOND)),
    26: "\n".join((BETT % f).strip() for f in BETTFARBEN),
}

# --- Modelle ("block/..." und "item/...") und Blockzustände ("S:..."), Gegenstandsbeschreibungen ("J:...") ---
FARBEN = "white orange magenta light_blue yellow lime pink gray cyan purple blue brown green red black".split()
HOELZER = "oak spruce birch jungle acacia dark_oak".split()

# Namen, die es vorher und nachher gibt, die aber etwas anderes bezeichnen.
VERTAUSCHT = {3: """block/activator_rail_raised_ne block/anvil block/farmland block/grass block/piston block/piston_head
block/piston_head_short block/pumpkin block/rail_raised_ne block/rail_raised_sw block/torch item/grass item/melon
item/nether_brick item/shulker_box item/smooth_red_sandstone item/smooth_sandstone item/snow item/tall_grass""".split()}

MODELLE = {
    0: """
item/boat item/oak_boat
block/heavy_pressure_plate_inventory block/heavy_pressure_plate_up
block/light_pressure_plate_inventory block/light_pressure_plate_up
block/stone_pressure_plate_inventory block/stone_pressure_plate_up
block/wooden_pressure_plate_inventory block/wooden_pressure_plate_up
""",
    3: "\n".join(f"block/{h}_bark block/{h}_wood" for h in HOELZER) + "\n" + "\n".join(
        f"block/{a}_raised_{r} block/{n}_raised_{r}" for r in ("ne", "sw") for a, n in (
            ("activator_rail_active", "activator_rail_on"), ("detector_rail_powered", "detector_rail_on"),
            ("golden_rail_active", "powered_rail_on"), ("golden_rail", "powered_rail"), ("normal_rail", "rail"))) + """
block/rail_raised_ne block/template_rail_raised_ne
block/rail_raised_sw block/template_rail_raised_sw
block/anvil block/template_anvil
block/anvil_undamaged block/anvil
block/anvil_slightly_damaged block/chipped_anvil
block/anvil_very_damaged block/damaged_anvil
block/farmland block/template_farmland
block/farmland_dry block/farmland
block/grass_normal block/grass_block
block/grass block/grass_block
block/tall_grass block/grass
block/piston block/template_piston
block/piston_normal block/piston
block/piston_head block/template_piston_head
block/piston_head_normal block/piston_head
block/piston_head_short block/template_piston_head_short
block/piston_head_short_normal block/piston_head_short
block/pumpkin block/carved_pumpkin
block/slime block/slime_block
block/torch block/template_torch
block/normal_torch block/torch
block/lit_redstone_torch block/redstone_torch
block/unlit_redstone_torch block/redstone_torch_off
item/anvil_intact item/anvil
item/anvil_slightly_damaged item/chipped_anvil
item/anvil_very_damaged item/damaged_anvil
item/grass item/grass_block
item/tall_grass item/grass
item/double_grass item/tall_grass
item/melon item/melon_slice
item/melon_block item/melon
item/nether_brick item/nether_bricks
item/netherbrick item/nether_brick
item/shulker_box item/template_shulker_box
item/silver_shulker_box item/light_gray_shulker_box
item/skull_dragon item/dragon_head
item/slime item/slime_block
item/smooth_sandstone item/cut_sandstone
item/smooth_red_sandstone item/cut_red_sandstone
item/snow item/snow_block
item/snow_layer item/snow
""",
    4: "S:sign S:oak_sign\nS:wall_sign S:oak_wall_sign",
    8: """
S:grass_path S:dirt_path
block/cauldron_level1 block/water_cauldron_level1
block/cauldron_level2 block/water_cauldron_level2
block/cauldron_level3 block/water_cauldron_full
""",
    15: "S:grass S:short_grass",
    23: "S:chain S:iron_chain\nJ:chain J:iron_chain\nblock/chain block/iron_chain",
}
MODELLE_NICHT = {"item/zombie_pigman_spawn_egg"}

# Blockzustände 1.12 -> 1.13. Links der alte, rechts der neue Name, in Klammern die Bedingungen, die sich ändern.
# Alle anderen Eigenschaften müssen auf beiden Seiten gleich heißen. "y=" dreht zusätzlich.
STEINPLATTEN = "brick cobblestone nether_brick quartz red_sandstone sandstone stone_brick stone".split()
ZUSTAND = """
brick_block bricks
chiseled_brick_monster_egg infested_chiseled_stone_bricks
cobblestone_monster_egg infested_cobblestone
cracked_brick_monster_egg infested_cracked_stone_bricks
mossy_brick_monster_egg infested_mossy_stone_bricks
stone_brick_monster_egg infested_stone_bricks
stone_monster_egg infested_stone
chiseled_stonebrick chiseled_stone_bricks
cracked_stonebrick cracked_stone_bricks
mossy_stonebrick mossy_stone_bricks
stonebrick stone_bricks
end_bricks end_stone_bricks
hardened_clay terracotta
houstonia azure_bluet
magma magma_block
melon_block melon
mob_spawner spawner
nether_brick nether_bricks
red_nether_brick red_nether_bricks
noteblock note_block
quartz_ore nether_quartz_ore
reeds sugar_cane
slime slime_block
smooth_andesite polished_andesite
smooth_diorite polished_diorite
smooth_granite polished_granite
snow snow_block
snow_layer snow
smooth_sandstone cut_sandstone
smooth_red_sandstone cut_red_sandstone
tall_grass grass
waterlily lily_pad
web cobweb
quartz_column quartz_pillar
portal nether_portal
pumpkin carved_pumpkin
lit_pumpkin jack_o_lantern
golden_rail powered_rail
grass grass_block
stone_stairs cobblestone_stairs
trapdoor oak_trapdoor
fence oak_fence
fence_gate oak_fence_gate
wooden_door oak_door
wooden_pressure_plate oak_pressure_plate
double_fern large_fern
double_grass tall_grass
double_rose rose_bush
paeonia peony
syringa lilac
furnace furnace[lit=false]
lit_furnace furnace[lit=true]
redstone_lamp redstone_lamp[lit=false]
lit_redstone_lamp redstone_lamp[lit=true]
redstone_ore redstone_ore[lit=false]
lit_redstone_ore redstone_ore[lit=true]
powered_repeater repeater[powered=true]
unpowered_repeater repeater[powered=false]
unpowered_comparator comparator
powered_comparator comparator
item_frame[normal] item_frame[map=false]
item_frame[map] item_frame[map=true]
sponge[wet=false] sponge
sponge[wet=true] wet_sponge
torch[facing=up] torch
torch[facing=*] wall_torch[facing=*]
redstone_torch[facing=up] redstone_torch[lit=true]
redstone_torch[facing=*] redstone_wall_torch[facing=*,lit=true]
unlit_redstone_torch[facing=up] redstone_torch[lit=false]
unlit_redstone_torch[facing=*] redstone_wall_torch[facing=*,lit=false]
melon_stem[facing=up] melon_stem
melon_stem[age=7,facing=*] attached_melon_stem[facing=*]
pumpkin_stem[facing=up] pumpkin_stem
pumpkin_stem[age=7,facing=*] attached_pumpkin_stem[facing=*]
anvil[damage=0] anvil
anvil[damage=1] chipped_anvil
anvil[damage=2] damaged_anvil
lever[facing=down_x] lever[face=ceiling,facing=west]
lever[facing=down_x] lever[face=ceiling,facing=east] 180
lever[facing=down_z] lever[face=ceiling,facing=north]
lever[facing=down_z] lever[face=ceiling,facing=south] 180
lever[facing=up_x] lever[face=floor,facing=west]
lever[facing=up_x] lever[face=floor,facing=east] 180
lever[facing=up_z] lever[face=floor,facing=north]
lever[facing=up_z] lever[face=floor,facing=south] 180
lever[facing=*] lever[face=wall,facing=*]
purpur_slab[half=bottom,variant=default] purpur_slab[type=bottom]
purpur_slab[half=top,variant=default] purpur_slab[type=top]
purpur_double_slab[variant=default] purpur_slab[type=double]
wood_old_slab[half=bottom] petrified_oak_slab[type=bottom]
wood_old_slab[half=top] petrified_oak_slab[type=top]
wood_old_double_slab petrified_oak_slab[type=double]
flower_pot[contents=empty] flower_pot
flower_pot[contents=rose] potted_poppy
flower_pot[contents=houstonia] potted_azure_bluet
flower_pot[contents=mushroom_brown] potted_brown_mushroom
flower_pot[contents=mushroom_red] potted_red_mushroom
silver_stained_hardened_clay light_gray_terracotta
""".strip().split("\n")
ZUSTAND += [f"flower_pot[contents={b}] potted_{b}" for b in [f"{h}_sapling" for h in HOELZER] + """allium blue_orchid cactus
dandelion dead_bush fern orange_tulip oxeye_daisy pink_tulip red_tulip white_tulip""".split()]
ZUSTAND += [f"{p}_slab[half={h}] {p}_slab[type={h}]" for p in STEINPLATTEN + HOELZER for h in ("bottom", "top")]
ZUSTAND += [f"{p}_double_slab {p}_slab[type=double]" for p in STEINPLATTEN + HOELZER]
ZUSTAND += [f"{h}_log[axis={a}] {h}_{n}" for h in HOELZER for a, n in (("none", "wood"), ("*", "log[axis=*]"))] + [f"{h}_sapling[stage=0] {h}_sapling" for h in HOELZER]
ZUSTAND += [f"{f}_stained_hardened_clay {f}_terracotta" for f in FARBEN]
ZUSTAND += [f"silver_{t} light_gray_{t}" for t in ("carpet", "concrete", "concrete_powder", "glazed_terracotta",
                                                    "stained_glass", "stained_glass_pane", "wool")]
ZUSTAND += [f"{a}_button[facing={v}] {n}_button[face={w},facing={r}] {d}".rstrip(" 0") + ("0" if d else "")
            for a, n in (("stone", "stone"), ("wooden", "oak"))
            for v, w, r, d in (("up", "floor", "north", 0), ("up", "floor", "east", 90), ("up", "floor", "south", 180),
                               ("up", "floor", "west", 270), ("down", "ceiling", "south", 0), ("down", "ceiling", "west", 90),
                               ("down", "ceiling", "north", 180), ("down", "ceiling", "east", 270), ("*", "wall", "*", 0))]
ZUSTAND += [f"daylight_detector{a}[power={n}] daylight_detector[inverted={w}]"
            for a, w in (("", "false"), ("_inverted", "true")) for n in range(16)]
