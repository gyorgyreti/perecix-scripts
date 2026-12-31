import type { Content } from './api';
import { app } from './info.svelte';

export const TEMPLATES = ['tplEmpty', 'tplCommand', 'tplAi', 'tplLogin'] as const;
export type Template = (typeof TEMPLATES)[number];

const head = (name: string, uses: string[], more = '') => `# /// script
# requires-python = ">=3.13"
# dependencies = []
#
# [tool.perecix]
# name = ${JSON.stringify(name)}
# description = ""
# version = 1
# systems = ["${app.info.platform}"]
# uses = [${uses.map((u) => JSON.stringify(u)).join(', ')}]
${more}# ///

`;

const schema = (properties: object, required: string[]) => JSON.stringify({ type: 'object', required, properties }, null, 2) + '\n';

/** What a new script begins with. */
export function template(which: Template, name: string): Content {
  const w = (hu: string, en: string) => JSON.stringify(app.info.lang === 'hu' ? hu : en);
  switch (which) {
    case 'tplEmpty':
      return { schema: '', source: `${head(name, [])}from perecix import log, step

with step(${w('Első lépés', 'First step')}):
    log(${w('Itt tart', 'It is here')})
` };
    case 'tplCommand':
      return {
        schema: schema({ folder: { type: 'string', format: 'folder', title: JSON.parse(w('Mappa', 'Folder')) } }, ['folder']),
        source: `${head(name, ['run:git'], '#\n# [[tool.perecix.programs]]\n# name = "Git"\n# url = "https://git-scm.com/downloads"\n')}from perecix import inputs, result, run, step

with step(${w('Állapot lekérése', 'Reading the state')}, timeout=60) as s:
    changed = run("git status --short", cwd=inputs.folder).lines()

result(changed=len(changed))
`,
      };
    case 'tplAi':
      return {
        schema: schema({ topic: { type: 'string', title: JSON.parse(w('Téma', 'Topic')) } }, ['topic']),
        source: `${head(name, [])}from perecix import ai, inputs, result, you

draft = ai.turn(
    ${w('Vázlat', 'Draft')},
    f${w('Írj rövid vázlatot erről: {inputs.topic}', 'Write a short draft about this: {inputs.topic}')},
    returns={"text": ${w('a vázlat', 'the draft')}},
)

you.turn(${w('Ellenőrzés', 'Check')}, draft.text)

result(text=draft.text)
`,
      };
    case 'tplLogin':
      return { schema: '', source: `${head(name, [`ui:${JSON.parse(w('Az ablak címe', 'Title of the window'))}`, `safe:${JSON.parse(w('A bejegyzés neve', 'Name of the entry'))}`], '#\n# [[tool.perecix.programs]]\n# name = "Perecix Safe"\n# version = ">=1.1"\n# url = "https://perecix.hu/safe/"\n')}from perecix import safe, step, ui

WINDOW = ${w('Az ablak címe', 'Title of the window')}
ENTRY = ${w('A bejegyzés neve', 'Name of the entry')}

with step(${w('Megnyitás', 'Opening')}, timeout=30):
    win = ui.open(WINDOW)

with step(${w('Felhasználónév és jelszó', 'User name and password')}, retry=1):
    safe.copy(ENTRY, "username")
    win.field(${w('Felhasználónév', 'User name')}).paste()
    safe.copy(ENTRY, "password")
    win.password().paste()
    win.press("Enter")
` };
  }
}
