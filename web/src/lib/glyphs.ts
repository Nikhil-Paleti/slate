// slate's own glyphs, added to mica's icon set so `Icon` draws them like
// mica's: strokes on a 24px grid, no fills. Import this module before
// drawing one of them.
import { addIcons } from 'mica';

addIcons({
  // An agent's change: a four-point spark.
  sparkle: 'M12 3.5l2.2 6.3 6.3 2.2-6.3 2.2-2.2 6.3-2.2-6.3-6.3-2.2 6.3-2.2Z',
});
