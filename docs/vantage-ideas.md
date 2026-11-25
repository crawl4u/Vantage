# Vantage menu: features to add later

A running list of things the menu work has shown we should build. Add to it as new gaps appear; remove an item when
it ships. Items are grouped by where they live, not ranked.

## Mods page and card previews

- Inventory card: draw each stack's enchantment glint and durability bar, and let the sample items follow the player's
  own hotbar contents (an opt-in "show my items" switch).
- Potion status card: show several effects with their levels and the blink of an effect about to run out, in the
  chosen Normal or Minimal mode.
- Cards for every remaining Glyph mod (see `mod_icons.rs`): render the mod's real output where it has one, such as the
  hitbox, block outline and light-spot overlays.
- Item icons for any pack texture (not only items): a general "pack texture" primitive with tinting, so cards can
  show effect, particle and GUI sprites.
- Card previews follow the element's saved style (colour, opacity, size) instead of its defaults.

## Preferences

Preferences now lists the theme, the menu key, snap to guides, centre lines and the menu blur look. Settings that
should join it:

- Menu scale (the window's size independent of the game's GUI scale) and a compact layout.
- Reduced motion: shorter or no open, close and page animations.
- Menu sounds (clicks and hover) with a volume.
- Language and number or time format (12 or 24 hour) applied to every HUD element.
- Notification centre: which events post a notice (updates, profile loads, share codes).
- Default values for new elements: shadow, rounded corners, text colour and background opacity.
- Remember the last open page and scroll position between sessions (the page is remembered within a session now).
- Search: remember recent searches and filters.

## Pages that are placeholders

- Screenshots: a browser of the game's screenshots folder with open, copy and delete.
- Wardrobe: choose and preview cosmetics from the player's account.
- Changelog: release notes shown in the menu.
- Themes: the page shows a card for Vantage Dark and Vantage Light. Still to add: more palettes (the reference page has
  four cards), an Accent colour row with a colour picker, and an Animations switch (on: the open, close and page
  animations; off: reduced motion). Both rows need new saved settings, and the card previews should follow the accent.
- Sidebar footer: the player's name and head from the signed-in account.

## HUD editor

The editor has a scene-drawn toolbar (Lines, Grid, HUDs, Settings, undo, redo, Reset, Done); a library of HUD cards with a search field (click a card to add it, or drag it onto the screen); a dock with Layout, Style and Settings tabs and a search over its rows; an action bar over the picked HUD (lock, settings, remove and a size badge); a right-click context menu; a guided tour on first open; a shortcuts pill and sheet; round handles; outlines that are brighter under the pointer and brightest once picked; a marquee, Shift clicks and groups for picking several HUDs, which then move and nudge together; a grid the HUDs snap to; Alt to measure the gap between two HUDs; arrow-key nudging; copy and paste of a HUD's look (Ctrl+C, Ctrl+V); undo and redo of up to 100 layouts; and keys for G, Delete and the Ctrl shortcuts. Still to build from the reference editor (decided: these wait for a later date):

- Duplicating a HUD: each HUD exists once today, so a copy needs more than one instance of a HUD.
- Snapping to equal gaps, with guide lines and gap markers.
- Merging touching HUD backgrounds into one shape.
- Anchoring one HUD to a point of another, so its place follows.
- Hiding a HUD without taking it off the screen, apart from the lock.
- Resizing several picked HUDs together, and the dock editing all of them at once (it follows the one the editor is on).
- The tour pointing at the parts of the editor it talks about.

## Menu toolkit

- Scroll bars on every scrolling area, with dragging (the Mods grid and option pages have it).
- Keyboard navigation of the grid and the option rows.
- A shared way to time page builds in a test without the wall clock, so a slow page fails CI (the General page took
  125 ms a frame before its keybind owners were looked up once).
- The mod API's item and texture drawing primitives, once a first-party mod needs them outside the menu.

## Features held back by the old mod API

The list of what the mod could not build (compiled 16 Nov 2026) checked against this tree. Vantage now runs natively:
its host is `app/src/modding/vantage/host.rs`, which implements the player-state, HUD, input, camera, environment,
gameplay, terrain and drawing modules, and leaves `action_filter`, `events`, `render`, `screen`, `sound_handling` and
`teleport_handling` at their refusing defaults. Its presentation module sets nametag styles, nametag rules and actor
tints, but not tooltip lines, annotations or chat actions.

Gone with the move (ignore): the 512 controls, 320 KB and 8 dropdown options per panel and the bindings per surface
(pages are drawn by the toolkit; a choice lists every option); the Mods grid scroll bar that could not be restyled; the
crosshair preview outline width; the per-frame fuel (native code has no allowance); PvP Info (built).

The mod API has the modules, the native host does not wire them yet:

- `render` (WGSL post passes with a depth option, and world primitives): Fog Customizer, Damage Tint, Custom Skies, a
  Motion Blur from camera speed, Light Overlay, and the Weather Changer's rain.
- `presentation` chat actions, with `player-state.read-chat`: Waypoints "Add from chat" (click the coordinates in a message).
- `presentation` annotations and tooltip lines: Tab Editor, Nick Hider (tags only), Shulker Preview lines, Cooldowns text.
- `sound-handling`: Better Sounds (cancel only) and Kill Sounds (cancelling is all it can do; playing one needs a new import).
- `events` and `screen`: cues between mods and JSON-UI views over the vanilla screens.

Still needing something the API does not have: textures, models and rendering of game assets (3D Skins, Shiny Pots,
Glint Colorizer, 2D Items, Item Customizer, Item Physics, Mob Size, Particle Changer); reading or restyling vanilla UI
(Boss Bar, Action Bar, Titles, Attack Indicator, Shulker Preview, Scrollable Tooltips, Horse Stats, Team View, Pack
Display, F3 Display, GUI Scale, Chat restyle, inventory and pause-screen blur); the network and the disk (ReplayMod,
Mumble Link, Radio, Media Player, Screenshot Uploader, Tier Tagger, WorldEdit CUI, Hive stats); data the host does not
expose (Memory Usage, Item Tracker, Knockback Trainer, Speclook, Rewind, the Coordinates biome and active renderers, a
FOV changer past narrowing, true Freelook); and moving the game's own sidebar.
