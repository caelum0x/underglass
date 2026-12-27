// Every frame is a function of the time alone: `render(t)` sets each part from t and nothing
// else, and returns a mark of what is on screen, so that an unchanged frame is not drawn twice.
(() => {
  const RISE = 10; // px a line comes up by
  const FADE = 0.27; // 8 frames
  const make = (tag, name, text) => {
    const element = document.createElement(tag);
    if (name) element.className = name;
    if (text !== undefined) element.textContent = text;
    return element;
  };
  // cubic-bezier(0.22, 1, 0.36, 1), close enough as a quint
  const ease = (x) => 1 - (1 - Math.min(1, Math.max(0, x))) ** 5;

  let parts = [];
  let total = 0;
  const cues = { scenes: [], keys: [] };

  function card(holder, scene, from, sign) {
    const { kicker, lines = [], accent, small, list } = scene.card;
    holder.classList.add('card');
    const shown = [];
    const add = (element, after) => {
      holder.append(element);
      shown.push({ element, at: from + after });
    };
    if (scene.card.sign) {
      const wrap = make('div');
      wrap.innerHTML = sign;
      add(wrap, 0.15);
    }
    if (kicker && !list) add(make('div', 'kicker', kicker), 0.2);
    lines.forEach((line, i) => add(make('div', 'big', line), 0.4 + i * 0.3));
    if (accent) {
      add(make('div', 'big accent', accent), 2.2);
      cues.keys.push(from + 2.2);
    }
    if (list) {
      const items = make('ul');
      holder.append(items);
      const title = make('li', 'kicker', kicker);
      items.append(title);
      shown.push({ element: title, at: from + 0.2 });
      list.forEach((text, i) => {
        const item = make('li', '', text);
        items.append(item);
        shown.push({ element: item, at: from + 0.9 + i * 1.1 });
      });
    }
    if (small) add(make('div', 'small', small), accent ? 3.4 : 1.4);
    return shown;
  }

  function terminalScene(holder, scene, from, images) {
    const head = make('h1', '', scene.head);
    const sub = make('h2', '', scene.sub);
    const body = make('div', 'body');
    holder.append(head, sub, body);
    const shown = [
      // The first scene is on screen from its first frame: what is silent is seen at once.
      { element: head, at: scene.quick ? from - 1 : from + 0.1 },
      { element: sub, at: scene.quick ? from - 1 : from + 0.55 },
    ];
    if (scene.image) {
      const picture = make('img');
      picture.src = images[scene.image];
      body.append(picture);
      shown.push({ element: picture, at: from + 0.9 });
      return shown;
    }
    const view = window.terminal(scene.shot);
    // As large as its widest line and its number of lines allow; the mono face advances 0.6 em.
    const widest = Math.max(...scene.shot.rows.map((row) => row.text.length + 2));
    const tall = scene.shot.rows.length;
    view.style.fontSize = `${Math.min(30, 1660 / (widest * 0.6 + 3), 770 / (tall * 1.55 + 5)).toFixed(1)}px`;
    body.append(view);
    shown.push({ element: view, at: scene.quick ? from - 1 : from + 0.7 });
    let cursor = scene.quick ? from + 0.5 : from + 1.3;
    view.querySelectorAll('.line').forEach((element, i) => {
      const { kind, text } = scene.shot.rows[i];
      if (kind === 'prompt' && scene.quick && i === 0) {
        shown.push({ element, at: from - 1, still: true });
        cursor += 0.2;
        return;
      }
      if (kind === 'prompt') {
        const length = Math.min(scene.quick ? 0.7 : 1.1, text.length * 0.022);
        shown.push({ element, at: cursor, typed: { text, length } });
        cursor += length + 0.45;
        return;
      }
      if (kind === 'key') {
        cursor += 0.35;
        cues.keys.push(cursor);
      }
      shown.push({ element, at: cursor, still: true });
      cursor += kind === 'gap' ? 0.3 : kind === 'key' ? 0.55 : 0.11;
    });
    if (cursor > from + scene.for - 2.5) {
      throw new Error(`"${scene.head}" shows its last line ${(from + scene.for - cursor).toFixed(1)} s before it ends`);
    }
    return shown;
  }

  window.load = async ({ scenes, sign, images }) => {
    let from = 0;
    parts = scenes.map((scene) => {
      const holder = make('div', 'scene');
      document.body.append(holder);
      cues.scenes.push(from);
      const shown = scene.card
        ? card(holder, scene, from, sign)
        : terminalScene(holder, scene, from, images);
      const part = { holder, shown, from, to: from + scene.for };
      from = part.to;
      return part;
    });
    total = from;
    await document.fonts.ready;
    await Promise.all([...document.images].map((image) => image.decode()));
    return { total, ...cues };
  };

  window.render = (t) => {
    const marks = [];
    for (const part of parts) {
      const on = t >= part.from && t < part.to;
      // A scene leaves in its last nine frames.
      const opacity = on ? Math.min(1, (part.to - t) / 0.3) : 0;
      part.holder.style.opacity = opacity.toFixed(3);
      part.holder.style.visibility = on ? 'visible' : 'hidden';
      if (!on) continue;
      marks.push(part.from, opacity.toFixed(3));
      for (const { element, at, typed, still } of part.shown) {
        if (typed) {
          const done = Math.min(1, Math.max(0, (t - at) / typed.length));
          const text = typed.text.slice(0, Math.round(done * typed.text.length));
          element.textContent = text;
          element.style.opacity = t >= at ? '1' : '0';
          marks.push(text.length, t >= at ? 1 : 0);
          continue;
        }
        const k = ease((t - at) / FADE);
        element.style.opacity = k.toFixed(3);
        element.style.transform = still ? '' : `translateY(${((1 - k) * RISE).toFixed(2)}px)`;
        marks.push(k.toFixed(3));
      }
    }
    return marks.join(',');
  };
  window.ready = true;
})();
