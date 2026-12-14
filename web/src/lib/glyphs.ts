// mica's extra icons for activities and hobbies (habit and interest
// icons, the compass), which mica 0.14 no longer builds in. main.ts
// imports this module; so does anything that draws one of them.
import { addIcons } from 'mica';
import { extraIcons } from 'mica/icons/extra';

addIcons(extraIcons);
