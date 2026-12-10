/**
 * Steam Input (Tauri on Windows/macOS, Electron on Linux/Steam Deck): every controller Steam
 * handles — the Steam Controller, the Deck, and any pad Steam Input is on for — read through the
 * game's actions (steam_input/action_manifest.txt) and laid out as a standard Web Gamepad, so
 * the rest of the input code needs no second path.
 *
 * Each action presses the button it is bound to in the game's own gamepad bindings, so
 * in-game rebinding still applies. Steam pads get indices from STEAM_PAD_INDEX on, apart from
 * the browser's. While Steam reports any controller, the browser's pads are left out: Steam
 * also shows its controllers to the browser as a virtual pad, which would count them twice.
 */

const SET = 'GameControls';
const DIGITAL = [
    'confirm', 'cancel', 'end_turn', 'menu',
    'move_up', 'move_down', 'move_left', 'move_right',
    'gamepad_drag',
];
const STICKS = ['cursor_move', 'map_pan'];
const TRIGGERS = ['zoom_in', 'zoom_out'];
/** the standard button each action falls back to when it has no gamepad binding */
const DEFAULT_BUTTON = {
    confirm: 0, cancel: 2, end_turn: 3, menu: 9,
    move_up: 12, move_down: 13, move_left: 14, move_right: 15,
    gamepad_drag: 1, zoom_in: 7, zoom_out: 6,
};
export const STEAM_PAD_INDEX = 100;

let started = false;
let ready = false;
let polling = false;
let last = null; // { controllers: [...] }
let lastTick = -1;
/** the game's gamepad bindings (action → button indices), set by InputManager */
let bindingsSource = () => ({});

export function setSteamPadBindings(source) {
    bindingsSource = source;
}

function start() {
    if (started) return;
    started = true;
    const steam = window.steam;
    if (!steam?.inputInit || !steam?.inputPoll) return;
    if (localStorage.getItem('dicy_steam_input') === 'off') return;
    Promise.resolve(steam.inputInit(SET, DIGITAL, [...STICKS, ...TRIGGERS]))
        .then((ok) => { ready = !!ok; })
        .catch(() => {});
}

/** once a frame: ask Steam for the next state (the answer lands a frame later) */
function tick() {
    const frame = Math.floor(performance.now() / 4); // several callers a frame: one poll
    if (frame === lastTick) return;
    lastTick = frame;
    start();
    if (!ready || polling) return;
    polling = true;
    Promise.resolve(window.steam.inputPoll())
        .then((p) => { last = p; })
        .catch(() => {})
        .finally(() => { polling = false; });
}

function buttonFor(action) {
    const bound = bindingsSource()?.[action];
    return Array.isArray(bound) && bound.length > 0 ? bound[0] : DEFAULT_BUTTON[action];
}

function toPad(c, i) {
    const buttons = Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 }));
    const press = (index, value) => {
        const b = buttons[index];
        if (!b || value <= b.value) return;
        b.value = value;
        b.pressed = value > 0.5;
        b.touched = value > 0;
    };
    for (const action of DIGITAL) if (c.digital?.[action]) press(buttonFor(action), 1);
    for (const action of TRIGGERS) press(buttonFor(action), c.analog?.[action]?.x ?? 0);
    const stick = (name) => c.analog?.[name] ?? { x: 0, y: 0 };
    const cursor = stick('cursor_move');
    const pan = stick('map_pan');
    return {
        index: STEAM_PAD_INDEX + i,
        id: `Steam Input ${c.type}`,
        connected: true,
        mapping: 'standard',
        timestamp: performance.now(),
        buttons,
        // Steam's sticks are y-up, the standard pad's y-down
        axes: [cursor.x, -cursor.y, pan.x, -pan.y],
    };
}

/** the controllers Steam Input handles, as standard pads (none outside Steam) */
export function steamPads() {
    tick();
    const list = last?.controllers;
    return Array.isArray(list) ? list.map(toPad) : [];
}

/** every local pad: Steam's when Steam reports any, else the browser's */
export function localGamepads() {
    const steam = steamPads();
    if (steam.length > 0) return steam;
    return Array.from(navigator.getGamepads?.() ?? []).filter(Boolean);
}

/** a local pad by its index (browser index, or STEAM_PAD_INDEX + n) */
export function localGamepadByIndex(index) {
    return localGamepads().find((gp) => gp.index === index) ?? null;
}
