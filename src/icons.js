/* Minimal, cohesive 24px icon set (stroke 1.9, round caps/joins). */

const P = {
  folder:
    '<path d="M3.2 7.4A2.4 2.4 0 0 1 5.6 5h3.1c.7 0 1.35.3 1.8.85l1 1.2h6.9A2.4 2.4 0 0 1 20.8 9.4v7.2A2.4 2.4 0 0 1 18.4 19H5.6a2.4 2.4 0 0 1-2.4-2.4z"/>',
  folderOpen:
    '<path d="M3.2 8.2A2.2 2.2 0 0 1 5.4 6h3.2c.66 0 1.28.3 1.7.8l.95 1.15h6.35A2.4 2.4 0 0 1 20 10.35v.4"/><path d="M4.1 10.8h15.2a1.7 1.7 0 0 1 1.66 2.07l-1.05 4.4A2 2 0 0 1 17.95 19H6.05a2 2 0 0 1-1.96-1.73L3.1 12.9a1.7 1.7 0 0 1 1-2.1z"/>',
  sparkle:
    '<path d="M12 3.5l1.72 4.9 4.78 1.6-4.78 1.6L12 16.5l-1.72-4.9L5.5 10l4.78-1.6z"/><path d="M18.2 15.2l.8 2.1 2.1.8-2.1.8-.8 2.1-.8-2.1-2.1-.8 2.1-.8z"/>',
  scan:
    '<path d="M4 8.4V6.2A2.2 2.2 0 0 1 6.2 4h2.2"/><path d="M15.6 4h2.2A2.2 2.2 0 0 1 20 6.2v2.2"/><path d="M20 15.6v2.2a2.2 2.2 0 0 1-2.2 2.2h-2.2"/><path d="M8.4 20H6.2A2.2 2.2 0 0 1 4 17.8v-2.2"/><path d="M4 12h16"/>',
  trash:
    '<path d="M4.5 7h15"/><path d="M9.5 7V5.4A1.4 1.4 0 0 1 10.9 4h2.2a1.4 1.4 0 0 1 1.4 1.4V7"/><path d="M6.3 7l.75 11.1a2 2 0 0 0 2 1.9h5.9a2 2 0 0 0 2-1.9L17.7 7"/><path d="M10 11v5M14 11v5"/>',
  image:
    '<rect x="3.5" y="4.5" width="17" height="15" rx="3.2"/><circle cx="9" cy="9.6" r="1.7"/><path d="M4.4 17.2l4.5-4.2a1.9 1.9 0 0 1 2.6.05l2.2 2.15 1.5-1.4a1.9 1.9 0 0 1 2.6.04l3.2 3.1"/>',
  check: '<path d="M4.8 12.6l4.7 4.7L19.4 6.9"/>',
  close: '<path d="M6.2 6.2l11.6 11.6M17.8 6.2L6.2 17.8"/>',
  chevronRight: '<path d="M9.5 5.5l6.5 6.5-6.5 6.5"/>',
  chevronDown: '<path d="M5.8 9.2l6.2 6.2 6.2-6.2"/>',
  plus: '<path d="M12 5.2v13.6M5.2 12h13.6"/>',
  minus: '<path d="M5.2 12h13.6"/>',
  refresh:
    '<path d="M19.2 9.2A7.6 7.6 0 1 0 20 13.4"/><path d="M19.6 4.6v4.9h-4.9"/>',
  play: '<path d="M8.2 5.6l10 6.4-10 6.4z"/>',
  stop: '<rect x="6.4" y="6.4" width="11.2" height="11.2" rx="2.4"/>',
  moon: '<path d="M20 14.2a8.1 8.1 0 0 1-10.2-10 8.1 8.1 0 1 0 10.2 10z"/>',
  sun: '<circle cx="12" cy="12" r="4.1"/><path d="M12 2.4v2.4M12 19.2v2.4M2.4 12h2.4M19.2 12h2.4M5.2 5.2l1.7 1.7M17.1 17.1l1.7 1.7M18.8 5.2l-1.7 1.7M6.9 17.1l-1.7 1.7"/>',
  palette:
    '<path d="M12 3.6a8.4 8.4 0 0 0 0 16.8c1.2 0 1.9-.8 1.9-1.8 0-.5-.2-.9-.5-1.3-.3-.4-.4-.8-.4-1.2 0-1 .8-1.8 1.8-1.8h1.1a4.5 4.5 0 0 0 4.5-4.5c0-3.5-3.7-6.2-8.4-6.2z"/><circle cx="8.1" cy="10.1" r="1.1"/><circle cx="12" cy="7.6" r="1.1"/><circle cx="15.9" cy="10.1" r="1.1"/>',
  tune: '<path d="M4.5 7.5h9M17.5 7.5h2M4.5 16.5h2M10.5 16.5h9"/><circle cx="15" cy="7.5" r="2.1"/><circle cx="9" cy="16.5" r="2.1"/>',
  shield:
    '<path d="M12 3.6l7 2.6v5.3c0 4.2-2.9 7.6-7 8.9-4.1-1.3-7-4.7-7-8.9V6.2z"/><path d="M9 11.9l2.1 2.1 4-4.3"/>',
  copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2.6"/><path d="M15.5 8.5V6.6A2.1 2.1 0 0 0 13.4 4.5H6.6A2.1 2.1 0 0 0 4.5 6.6v6.8a2.1 2.1 0 0 0 2.1 2.1h1.9"/>',
  external:
    '<path d="M13.5 4.5h6v6"/><path d="M19.5 4.5l-7.6 7.6"/><path d="M18 14v3.4a2.1 2.1 0 0 1-2.1 2.1H6.6a2.1 2.1 0 0 1-2.1-2.1V8.1A2.1 2.1 0 0 1 6.6 6H10"/>',
  warning:
    '<path d="M12 4.2l8.2 14.1a1.5 1.5 0 0 1-1.3 2.3H5.1a1.5 1.5 0 0 1-1.3-2.3z"/><path d="M12 9.6v4"/><circle cx="12" cy="16.8" r=".4"/>',
  info: '<circle cx="12" cy="12" r="8.4"/><path d="M12 11.2v5"/><circle cx="12" cy="8.2" r=".4"/>',
  error: '<circle cx="12" cy="12" r="8.4"/><path d="M8.9 8.9l6.2 6.2M15.1 8.9l-6.2 6.2"/>',
  layers:
    '<path d="M12 3.8l8.2 4.3-8.2 4.3-8.2-4.3z"/><path d="M3.8 12.4l8.2 4.3 8.2-4.3"/><path d="M3.8 16.4l8.2 4.3 8.2-4.3"/>',
  aperture:
    '<circle cx="12" cy="12" r="8.4"/><path d="M12 3.6v8.4M14.9 4.3l-4.5 7.7M20.4 12h-9M19.7 15.7l-8.4-2.3M12 20.4v-8.4M9.1 19.7l4.5-7.7M3.6 12h9M4.3 8.3l8.4 2.3"/>',
  camera:
    '<path d="M4.6 8.4h2.7l1.3-2h6.8l1.3 2h2.7A1.9 1.9 0 0 1 21.3 10.3v7.2a1.9 1.9 0 0 1-1.9 1.9H4.6a1.9 1.9 0 0 1-1.9-1.9v-7.2A1.9 1.9 0 0 1 4.6 8.4z"/><circle cx="12" cy="13.6" r="3.2"/>',
  clock: '<circle cx="12" cy="12" r="8.4"/><path d="M12 7.2V12l3.2 2"/>',
  minimize: '<path d="M5 12h14"/>',
  maximize: '<rect x="5.6" y="5.6" width="12.8" height="12.8" rx="2"/>',
  restore:
    '<rect x="4.8" y="8.4" width="10.8" height="10.8" rx="1.8"/><path d="M8.4 8.4V6.6a1.8 1.8 0 0 1 1.8-1.8h7.2a1.8 1.8 0 0 1 1.8 1.8v7.2a1.8 1.8 0 0 1-1.8 1.8h-1.8"/>',
  arrowRight: '<path d="M4.5 12h14"/><path d="M13.2 6.5l5.5 5.5-5.5 5.5"/>',
  selectAll:
    '<rect x="4.2" y="4.2" width="15.6" height="15.6" rx="4.2"/><path d="M8.2 12.2l2.6 2.6 5-5.2"/>',
  grid: '<rect x="4.2" y="4.2" width="6.6" height="6.6" rx="2"/><rect x="13.2" y="4.2" width="6.6" height="6.6" rx="2"/><rect x="4.2" y="13.2" width="6.6" height="6.6" rx="2"/><rect x="13.2" y="13.2" width="6.6" height="6.6" rx="2"/>',
  file: '<path d="M13.4 3.8H7.6A2.1 2.1 0 0 0 5.5 5.9v12.2a2.1 2.1 0 0 0 2.1 2.1h8.8a2.1 2.1 0 0 0 2.1-2.1V9z"/><path d="M13.4 3.8V9h5"/>',
};

export function icon(name, size = 20, extra = "") {
  const d = P[name] || P.info;
  return `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" ${extra}>${d}</svg>`;
}

export function iconFilled(name, size = 20) {
  const d = P[name] || P.info;
  return `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="currentColor" stroke="none" aria-hidden="true">${d}</svg>`;
}
