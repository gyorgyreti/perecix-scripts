// What a script's page finds in its window, as `perecix`. Put before the script's own HTML by page.rs.
(data, theme, number, texts) => {
  const root = document.documentElement, dark = matchMedia('(prefers-color-scheme: dark)');
  const paint = () => (root.dataset.theme = (theme === 'system' ? dark.matches : theme === 'dark') ? 'dark' : 'light');
  dark.addEventListener('change', paint);
  paint();

  let sent = false;
  async function say(what, value) {
    if (sent) return;
    const body = JSON.stringify(value ?? null);
    sent = true;
    // Until the script shows something new, or is over.
    const cover = Object.assign(document.createElement('div'), { className: 'perecix-busy' });
    cover.setAttribute('role', 'status');
    cover.append(...['works', 'waits'].map((k) => Object.assign(document.createElement('span'), { className: k, textContent: texts[k] })));
    document.body.inert = true;
    root.append(cover);
    const r = await fetch(`/${what}/${number}`, { method: 'POST', body }).catch((e) => e);
    if (r.ok) return;
    cover.remove();
    document.body.inert = false;
    sent = false;
    throw new Error(`the script did not get it: ${r.status ?? r}`);
  }
  window.perecix = Object.freeze({
    /** What the script has given to the page. */
    data,
    /** Gives this back to the script. */
    done: (value) => say('done', value),
    /** As if the user had closed the window: the script gets nothing. */
    close: () => say('close'),
  });
}
