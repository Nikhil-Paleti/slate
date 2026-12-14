// slate's own glyphs, added to mica's icon set so `Icon` draws them like
// mica's: strokes on a 24px grid, no fills, along with mica's extra icons
// for activities and hobbies (habit and interest icons, the compass).
// main.ts imports this module; so does anything that draws one of them.
import { addIcons } from 'mica';
import { extraIcons } from 'mica/icons/extra';

addIcons(extraIcons);
addIcons({
  // An agent's change: a four-point spark.
  sparkle: 'M12 3.5l2.2 6.3 6.3 2.2-6.3 2.2-2.2 6.3-2.2-6.3-6.3-2.2 6.3-2.2Z',
});
