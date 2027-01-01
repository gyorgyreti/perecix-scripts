// What the app says to a script when something does not go in a window or on the clipboard, for the user: in the language of the
// interface, and with what to do. The script and the AI get the English text (crates/scripts-desk), which is looked up here. What a
// script's own writer says goes through as it is.
import { app } from './info.svelte';

const AGAIN = ['Próbáld újra a scripttel.', 'Try again with the script.'];
const LOOK = ['Nézd meg, mi van a képernyőn, aztán próbáld újra a scripttel.', 'Look at what is on the screen, then try again with the script.'];
const KINDS: Record<string, string> = { button: 'gomb', field: 'mező', password: 'jelszómező', item: 'elem' };

/** The English text (`*`: anything), what it is in the two languages, and what to do. In `{0}` is what stands in place of the first `*`. */
const ERRORS: [string, string, string, string[]][] = [
  ['the window could not be read*', 'Az ablak tartalmát most nem lehetett kiolvasni, többszöri próbára sem.', 'What is in the window could not be read just now, though it was tried for a while.', LOOK],
  ['the window has been closed', 'Az ablak közben bezárult.', 'The window has been closed meanwhile.', AGAIN],
  ['the window did not come forward: *', 'Ez az ablak nem jött előre: {0}.', 'This window did not come forward: {0}.', ['Kattints rá, aztán próbáld újra a scripttel.', 'Click on it, then try again with the script.']],
  ['the window is still open', 'Az ablak még nyitva van.', 'The window is still open.', LOOK],
  ['the window does not answer while typing', 'Az ablak gépelés közben nem válaszol.', 'The window does not answer while typing.', LOOK],
  ['there is no such window: *', 'Nincs ilyen ablak: {0}.', 'There is no such window: {0}.', ['Nyisd meg, aztán próbáld újra a scripttel.', 'Open it, then try again with the script.']],
  ['there is no such window', 'Ez az ablak már nincs meg.', 'This window is not there any more.', AGAIN],
  ['there is no such * in the window: -', 'Az ablakban nincs ilyen: {0}.', 'The window has no {0}.', LOOK],
  ['there is no such * in the window: *', 'Az ablakban nincs ilyen {0}: {1}.', 'The window has no such {0}: {1}.', LOOK],
  ['there is no * in the Start menu', 'Nincs ilyen program a Start menüben: {0}.', 'There is no such program in the Start menu: {0}.', ['Telepítsd, vagy nyisd meg kézzel.', 'Install it, or open it yourself.']],
  ['there is no * among the apps', 'Nincs ilyen alkalmazás: {0}.', 'There is no such app: {0}.', ['Telepítsd, vagy nyisd meg kézzel.', 'Install it, or open it yourself.']],
  ['Windows did not ask for a password', 'A Windows nem kért jelszót.', 'Windows did not ask for a password.', LOOK],
  ['a password is asked for again: *', 'Újra jelszót kér, lehet, hogy az elsőt nem fogadta el.', 'A password is asked for again: the first one may not have been accepted.', ['Nézd meg az okát, mielőtt újra próbálod.', 'Look at why before you try again.']],
  ['the remote desktop did not connect in * seconds', 'A távoli asztal {0} másodpercen belül nem kapcsolódott.', 'The remote desktop did not connect in {0} seconds.', LOOK],
  ["it can't be seen: *", 'Ez most nem látszik az ablakban: {0}.', 'This can’t be seen in the window now: {0}.', LOOK],
  ['another window is in front of it: *', 'Egy másik ablak takarja: {0}.', 'Another window is in front of it: {0}.', ['Tedd félre, aztán próbáld újra a scripttel.', 'Move it away, then try again with the script.']],
  ['another window came forward while typing', 'Gépelés közben egy másik ablak jött előre, ezért megállt.', 'Another window came forward while typing, so it stopped.', ['Nézd meg, mi van már a mezőben, mielőtt újra próbálod.', 'Look at what is in the field already before you try again.']],
  ['the field could not be chosen: *', 'Nem sikerült a mezőbe lépni: {0}.', 'This field could not be chosen: {0}.', LOOK],
  ['the field could not be emptied', 'A mezőt nem sikerült kiüríteni.', 'The field could not be emptied.', LOOK],
  ['the field does not have in it what was typed', 'Nem az van a mezőben, amit a script beírt.', 'The field does not have in it what was typed.', LOOK],
  ['what was pasted did not get into the field', 'A beillesztett szöveg nem került a mezőbe.', 'What was pasted did not get into the field.', LOOK],
  ['another program is using the clipboard', 'A vágólapot most egy másik program használja.', 'Another program is using the clipboard.', AGAIN],
];

const holds = (pattern: string) => new RegExp(`^${pattern.split('*').map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('(.*?)')}( \\(line \\d+\\))?$`, 's');
const KNOWN = ERRORS.map(([en, ...rest]) => [holds(en), ...rest] as const);

export function errorText(text: string): string {
  const hu = app.info.lang === 'hu';
  for (const [known, inHu, inEn, todo] of KNOWN) {
    const m = known.exec(text);
    if (!m) continue;
    const parts = m.slice(1).map((p) => (hu && KINDS[p]) || p);
    return `${(hu ? inHu : inEn).replace(/\{(\d)\}/g, (_, n) => parts[+n] ?? '')} ${todo[hu ? 0 : 1]}`;
  }
  return text;
}
