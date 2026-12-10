#!/usr/bin/env python
"""
Writes steam_input/: the Steam Input action manifest and one official layout per controller
type. Steam finds the manifest through Steamworks → Steam Input → "Custom Configuration"
(path steam_input/action_manifest.txt, relative to the install folder); the Tauri build also
hands it to Steam itself (steam_input_init in src-tauri/src/lib.rs).

Files are .txt, not .vdf: game-ci's Steam upload (CLI <= v0.1.77) drops every *.vdf from the
depots. Steam reads them all the same.

The action names must match src/input/steam-input.js. Run after changing either:

    python scripts/steam-input-layouts.py
"""
import os

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'steam_input')
SET = 'GameControls'
# bump when a layout changes, so Steam offers the new one
REVISION = 1

STICKS = ['cursor_move', 'map_pan']
TRIGGERS = ['zoom_in', 'zoom_out']
BUTTONS = ['confirm', 'cancel', 'end_turn', 'menu', 'move_up', 'move_down', 'move_left', 'move_right', 'gamepad_drag']
TOKENS = {
    'cursor_move': 'Action_CursorMove', 'map_pan': 'Action_MapPan',
    'zoom_in': 'Action_ZoomIn', 'zoom_out': 'Action_ZoomOut',
    'confirm': 'Action_Confirm', 'cancel': 'Action_Cancel', 'end_turn': 'Action_EndTurn',
    'menu': 'Action_Menu', 'move_up': 'Action_MoveUp', 'move_down': 'Action_MoveDown',
    'move_left': 'Action_MoveLeft', 'move_right': 'Action_MoveRight',
    'gamepad_drag': 'Action_GamepadDrag',
}
LOCALIZATION = {
    'english': {
        'Set_GameControls': 'Game Controls', 'Action_CursorMove': 'Move Cursor', 'Action_MapPan': 'Pan Map',
        'Action_ZoomIn': 'Zoom In', 'Action_ZoomOut': 'Zoom Out', 'Action_Confirm': 'Select / Attack',
        'Action_Cancel': 'Deselect', 'Action_EndTurn': 'End Turn', 'Action_Menu': 'Main Menu',
        'Action_MoveUp': 'Attack Up', 'Action_MoveDown': 'Attack Down', 'Action_MoveLeft': 'Attack Left',
        'Action_MoveRight': 'Attack Right', 'Action_GamepadDrag': 'Hold to Pan Map',
        'ConfigTitle': 'DICEPTION', 'ConfigDesc': 'The official DICEPTION layout.',
    },
    'german': {
        'Set_GameControls': 'Spielsteuerung', 'Action_CursorMove': 'Cursor bewegen', 'Action_MapPan': 'Karte verschieben',
        'Action_ZoomIn': 'Heranzoomen', 'Action_ZoomOut': 'Herauszoomen', 'Action_Confirm': 'Auswählen / Angreifen',
        'Action_Cancel': 'Abwählen', 'Action_EndTurn': 'Zug beenden', 'Action_Menu': 'Hauptmenü',
        'Action_MoveUp': 'Angriff nach oben', 'Action_MoveDown': 'Angriff nach unten', 'Action_MoveLeft': 'Angriff nach links',
        'Action_MoveRight': 'Angriff nach rechts', 'Action_GamepadDrag': 'Halten zum Verschieben',
        'ConfigTitle': 'DICEPTION', 'ConfigDesc': 'Die offizielle DICEPTION-Belegung.',
    },
    'spanish': {
        'Set_GameControls': 'Controles del juego', 'Action_CursorMove': 'Mover el cursor', 'Action_MapPan': 'Mover el mapa',
        'Action_ZoomIn': 'Acercar', 'Action_ZoomOut': 'Alejar', 'Action_Confirm': 'Seleccionar / Atacar',
        'Action_Cancel': 'Deseleccionar', 'Action_EndTurn': 'Terminar turno', 'Action_Menu': 'Menú principal',
        'Action_MoveUp': 'Atacar arriba', 'Action_MoveDown': 'Atacar abajo', 'Action_MoveLeft': 'Atacar a la izquierda',
        'Action_MoveRight': 'Atacar a la derecha', 'Action_GamepadDrag': 'Mantener para mover el mapa',
        'ConfigTitle': 'DICEPTION', 'ConfigDesc': 'La configuración oficial de DICEPTION.',
    },
    'schinese': {
        'Set_GameControls': '游戏操作', 'Action_CursorMove': '移动光标', 'Action_MapPan': '拖动地图',
        'Action_ZoomIn': '放大', 'Action_ZoomOut': '缩小', 'Action_Confirm': '选择 / 进攻',
        'Action_Cancel': '取消选择', 'Action_EndTurn': '结束回合', 'Action_Menu': '主菜单',
        'Action_MoveUp': '向上进攻', 'Action_MoveDown': '向下进攻', 'Action_MoveLeft': '向左进攻',
        'Action_MoveRight': '向右进攻', 'Action_GamepadDrag': '按住以拖动地图',
        'ConfigTitle': 'DICEPTION', 'ConfigDesc': 'DICEPTION 官方按键配置。',
    },
}
# controller type → has trackpads
TYPES = {
    'controller_triton': True,
    'controller_neptune': True,
    'controller_steamcontroller_gordon': True,
    'controller_ps4': True,
    'controller_ps5': True,
    'controller_xboxone': False,
    'controller_switch_pro': False,
    'controller_generic': False,
}


def btn(inp, action):
    return (f'\t\t\t"{inp}"\n\t\t\t{{\n\t\t\t\t"activators"\n\t\t\t\t{{\n\t\t\t\t\t"Full_Press"\n\t\t\t\t\t{{\n'
            f'\t\t\t\t\t\t"bindings"\n\t\t\t\t\t\t{{\n\t\t\t\t\t\t\t"binding"\t\t"game_action {SET} {action}, , "\n'
            f'\t\t\t\t\t\t}}\n\t\t\t\t\t}}\n\t\t\t\t}}\n\t\t\t}}\n')


def group(gid, mode, inputs='', action=None):
    s = f'\t"group"\n\t{{\n\t\t"id"\t\t"{gid}"\n\t\t"mode"\t\t"{mode}"\n\t\t"inputs"\n\t\t{{\n{inputs}\t\t}}\n'
    if action:
        s += f'\t\t"gameactions"\n\t\t{{\n\t\t\t"{SET}"\t\t"{action}"\n\t\t}}\n'
    return s + '\t}\n'


def config(ctype, trackpads):
    # as the game's own gamepad defaults (src/input/key-bindings.js): A select, X deselect,
    # Y end turn, B held pans, Start menu, triggers zoom, D-pad attacks, stick clicks select / deselect
    groups = [
        (0, 'button_diamond', group(0, 'four_buttons', btn('button_a', 'confirm') + btn('button_b', 'gamepad_drag') + btn('button_x', 'cancel') + btn('button_y', 'end_turn'))),
        (1, 'switch', group(1, 'switches', btn('button_escape', 'menu'))),
        (2, 'left_trigger', group(2, 'trigger', action='zoom_out')),
        (3, 'right_trigger', group(3, 'trigger', action='zoom_in')),
        (4, 'joystick', group(4, 'joystick_move', btn('click', 'confirm'), action='cursor_move')),
        (5, 'right_joystick', group(5, 'joystick_move', btn('click', 'cancel'), action='map_pan')),
        (6, 'dpad', group(6, 'dpad', btn('dpad_north', 'move_up') + btn('dpad_south', 'move_down') + btn('dpad_west', 'move_left') + btn('dpad_east', 'move_right'))),
    ]
    if trackpads:
        # the right pad moves the cursor (its click selects), the left pans the map (its click deselects)
        groups += [
            (7, 'right_trackpad', group(7, 'joystick_move', btn('click', 'confirm'), action='cursor_move')),
            (8, 'left_trackpad', group(8, 'joystick_move', btn('click', 'cancel'), action='map_pan')),
        ]
    body = ''.join(g for _, _, g in groups)
    preset = ('\t"preset"\n\t{\n\t\t"id"\t\t"0"\n\t\t"name"\t\t"' + SET + '"\n\t\t"group_source_bindings"\n\t\t{\n'
              + ''.join(f'\t\t\t"{gid}"\t\t"{src} active"\n' for gid, src, _ in groups) + '\t\t}\n\t}\n')
    return ('"controller_mappings"\n{\n\t"version"\t\t"3"\n'
            f'\t"revision"\t\t"{REVISION}"\n'
            '\t"title"\t\t"#ConfigTitle"\n\t"description"\t\t"#ConfigDesc"\n'
            f'\t"controller_type"\t\t"{ctype}"\n'
            '\t"major_revision"\t\t"0"\n\t"minor_revision"\t\t"0"\n'
            f'{body}{preset}\t"settings"\n\t{{\n\t}}\n}}\n')


def manifest():
    conf = ''.join(f'\t\t"{t}"\n\t\t{{\n\t\t\t"0"\n\t\t\t{{\n\t\t\t\t"path"\t\t"config/{t}.txt"\n\t\t\t}}\n\t\t}}\n' for t in TYPES)
    sticks = ''.join(f'\t\t\t\t"{a}"\n\t\t\t\t{{\n\t\t\t\t\t"title"\t\t"#{TOKENS[a]}"\n\t\t\t\t\t"input_mode"\t\t"joystick_move"\n\t\t\t\t}}\n' for a in STICKS)
    triggers = ''.join(f'\t\t\t\t"{a}"\t\t"#{TOKENS[a]}"\n' for a in TRIGGERS)
    buttons = ''.join(f'\t\t\t\t"{a}"\t\t"#{TOKENS[a]}"\n' for a in BUTTONS)
    loc = ''.join(
        f'\t\t"{lang}"\n\t\t{{\n' + ''.join(f'\t\t\t"{k}"\t\t"{v}"\n' for k, v in words.items()) + '\t\t}\n'
        for lang, words in LOCALIZATION.items())
    return ('"Action Manifest"\n{\n\t"configurations"\n\t{\n' + conf + '\t}\n'
            f'\t"actions"\n\t{{\n\t\t"{SET}"\n\t\t{{\n\t\t\t"title"\t\t"#Set_GameControls"\n'
            '\t\t\t"StickPadGyro"\n\t\t\t{\n' + sticks + '\t\t\t}\n'
            '\t\t\t"AnalogTrigger"\n\t\t\t{\n' + triggers + '\t\t\t}\n'
            '\t\t\t"Button"\n\t\t\t{\n' + buttons + '\t\t\t}\n\t\t}\n\t}\n'
            '\t"localization"\n\t{\n' + loc + '\t}\n}\n')


os.makedirs(os.path.join(ROOT, 'config'), exist_ok=True)
for t, pads in TYPES.items():
    with open(os.path.join(ROOT, 'config', f'{t}.txt'), 'w', encoding='utf-8') as f:
        f.write(config(t, pads))
with open(os.path.join(ROOT, 'action_manifest.txt'), 'w', encoding='utf-8') as f:
    f.write(manifest())
print('steam_input/ written:', len(TYPES), 'layouts')
