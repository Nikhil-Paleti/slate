// The screens in the pictures. Add a line for one your pull request
// changes, and keep it only if every pull request should show it.
//
//   go     what to press: first in the sidebar (on a phone, the tabs), then on the page
//   then   anything more, given the Playwright page
//   see    text on the screen once it's ready
//   phone  false for a screen phones don't have

const key = (k) => (page) => page.keyboard.press(k);
const press = (name) => (page) => page.getByRole('button', { name, exact: true }).first().click();

export const screens = [
  { name: 'inbox', go: ['Inbox'], see: 'Fix the dripping tap' },
  { name: 'today', go: ['Today'], see: 'Draw the shed to scale' },
  { name: 'calendar', go: ['Calendar'], see: 'Draw the shed to scale' },
  { name: 'areas', go: ['Spaces'], see: 'Raised beds' },
  { name: 'area', go: ['Spaces', 'Home'], then: key('l'), see: 'Fix the dripping tap' },
  { name: 'area-in-its-color', go: ['Spaces', 'Garden'], then: key('l'), see: 'Set up drip watering' },
  { name: 'topic-list', go: ['Spaces', 'Build a tool shed'], then: key('l'), see: 'Order the timber' },
  { name: 'topic-board', go: ['Spaces', 'Build a tool shed'], then: key('b'), see: 'Order the timber', phone: false },
  { name: 'topic-canvas', go: ['Spaces', 'Build a tool shed'], then: key('v'), see: 'Order the timber', phone: false },
  { name: 'task', go: ['Inbox', 'Rehang the garden gate'], see: 'Straighten the post' },
  { name: 'habits', go: ['Habits'], see: 'Water the pots' },
  { name: 'settings', go: [], then: press('Settings'), see: 'This device' },
];
