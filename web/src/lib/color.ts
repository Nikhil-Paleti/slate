// Color in the app: everything is in one theme, so an area, a topic or a
// habit has no color of its own on a page, in the menu or in a list. Labels
// and canvas frames keep the colors he gives them.

/** The theme's color, for what mica draws gray when it's given none. */
export const THEME = 'var(--mica-primary)';

/** Every color the server takes for an area, a habit or a frame: mica's label hues, gray last. */
export const COLORS: readonly string[] = ['blue', 'orange', 'teal', 'amber', 'purple', 'pink', 'green', 'red', 'gray'];

/** Those colors, as a Select offers them. */
export const COLOR_OPTIONS: { value: string; label: string }[] = COLORS.map((c) => ({
  value: c,
  label: c[0]!.toUpperCase() + c.slice(1),
}));

/** The same after no color of its own, for an area, which follows the theme until he picks one. */
export const OWN_COLOR_OPTIONS = [{ value: '', label: 'Theme color' }, ...COLOR_OPTIONS];
