import { mount } from 'svelte';
import 'perecix-common/base.css';
import './app.css';
import { startInfo } from './lib/info.svelte';
import Bar from './views/Bar.svelte';
import Main from './views/Main.svelte';
import Tab from './views/Tab.svelte';
import TabPanel from './views/TabPanel.svelte';

const [view, ...rest] = location.hash.replace(/^#/, '').split('/');
const target = document.getElementById('app')!;
document.body.dataset.view = view;

// We draw first when the language and the theme are known, so that it does not flash in another language.
startInfo().then(() => {
  if (view === 'bar') mount(Bar, { target });
  else if (view === 'tab') mount(Tab, { target });
  else if (view === 'tab-panel') mount(TabPanel, { target });
  else mount(Main, { target, props: { route: rest.join('/') } });
});

window.addEventListener('contextmenu', (e) => {
  if (!(e.target as HTMLElement).closest('input, textarea, .cm-editor')) e.preventDefault();
});
