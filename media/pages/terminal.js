// Builds one terminal window from rows. Shared by the still pictures and the film.
window.terminal = ({ title, source, rows }) => {
  const make = (tag, name, text) => {
    const element = document.createElement(tag);
    if (name) element.className = name;
    if (text !== undefined) element.textContent = text;
    return element;
  };
  const view = make('div', 'window');
  const bar = make('div', 'bar');
  bar.append(make('b', '', title), make('span', '', source));
  const screen = make('div', 'screen');
  screen.append(...rows.map(({ text, kind }) => make('div', `line ${kind}`, text)));
  view.append(bar, screen);
  return view;
};
