// Melodify WebView Frontend - complete JS controller
// Communicates exclusively via window.pywebview.api (injected by pywebview)

const api = window.pywebview ? window.pywebview.api : null;

if (!api) {
  console.warn('pywebview api not found - running in limited mode');
}

const $ = (sel) => document.querySelector(sel);
const $$ = (sel) => Array.from(document.querySelectorAll(sel));

let currentView = 'home';
let currentPlaylist = null;
let playerState = { playing: false, paused: false, pos: 0, dur: 0, meta: null };
let pollTimer = null;
let accentColor = '#1DB954';

// ---------- Utilities ----------
function toast(msg, timeout = 2400) {
  const c = $('#toast-container');
  if (!c) return;
  const t = document.createElement('div');
  t.className = 'toast';
  t.textContent = msg;
  c.appendChild(t);
  setTimeout(() => {
    t.style.transition = 'opacity .2s';
    t.style.opacity = '0';
    setTimeout(() => t.remove(), 180);
  }, timeout);
}

function fmtTime(sec) {
  sec = Math.max(0, Math.floor(sec || 0));
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${m}:${s.toString().padStart(2, '0')}`;
}

function escapeHtml(s) {
  return String(s || '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
}

function setAccent(color) {
  accentColor = color || '#1DB954';
  document.documentElement.style.setProperty('--accent', accentColor);
  const h = adjustColor(accentColor, 1.12);
  const d = adjustColor(accentColor, 0.7);
  document.documentElement.style.setProperty('--acc-h', h);
  document.documentElement.style.setProperty('--acc-dim', d);
  // update any active buttons etc if needed
}

function adjustColor(hex, factor) {
  hex = hex.replace('#','');
  let r = parseInt(hex.substr(0,2),16), g = parseInt(hex.substr(2,2),16), b = parseInt(hex.substr(4,2),16);
  r = Math.round(Math.min(255, Math.max(0, r * factor)));
  g = Math.round(Math.min(255, Math.max(0, g * factor)));
  b = Math.round(Math.min(255, Math.max(0, b * factor)));
  return '#' + [r,g,b].map(v => v.toString(16).padStart(2,'0')).join('');
}

async function callApi(name, ...args) {
  if (!api || !api[name]) {
    console.warn('API missing:', name);
    return null;
  }
  try {
    return await api[name](...args);
  } catch (e) {
    console.error('api call failed', name, e);
    toast('Error: ' + (e.message || e));
    return null;
  }
}

// ---------- View Management ----------
const views = {
  home: renderHome,
  search: renderSearch,
  library: renderLibrary,
};

function showView(name, extra = null) {
  currentView = name;
  currentPlaylist = (name === 'playlist') ? extra : null;

  $$('#sidebar .nav-item').forEach(b => b.classList.toggle('active', b.dataset.view === name || (name === 'playlist' && b.dataset.view === 'library')));
  $('#search-container').classList.toggle('hidden', name !== 'search');

  const content = $('#content');
  content.innerHTML = '';

  if (name === 'playlist' && extra) {
    renderPlaylistView(extra, content);
  } else if (views[name]) {
    views[name](content);
  }
}

// ---------- Renderers ----------
async function renderHome(container) {
  container.innerHTML = `
    <h1>Home</h1>
    <div id="recs-section"></div>
    <div id="recent-section" style="margin-top:28px"></div>
  `;

  // Recommendations
  const recs = await callApi('get_recs') || [];
  const recsEl = $('#recs-section', container);
  if (recs.length) {
    recsEl.innerHTML = `<div class="section-title">Based on your library</div><div class="genre-grid"></div>`;
    const grid = recsEl.querySelector('.genre-grid');
    recs.slice(0,4).forEach(artist => {
      const b = document.createElement('button');
      b.className = 'genre-btn';
      b.style.background = `linear-gradient(135deg, ${accentColor}22, #222)`;
      b.textContent = artist;
      b.onclick = () => {
        $('#search-input').value = artist;
        showView('search');
        setTimeout(() => doSearch(artist), 60);
      };
      grid.appendChild(b);
    });
  } else {
    recsEl.innerHTML = `<div class="empty-state"><div class="big">♫</div><p>Play some songs to get personalized recommendations.</p></div>`;
  }

  // Recent
  const recentEl = $('#recent-section', container);
  const lib = await callApi('get_library') || [];
  const recent = lib.slice(0, 8);
  recentEl.innerHTML = `<div class="section-title">Recently played</div>`;
  if (!recent.length) {
    recentEl.innerHTML += `<p style="color:var(--fg2)">Your recently played tracks will appear here.</p>`;
    return;
  }
  const rowWrap = document.createElement('div');
  rowWrap.className = 'song-list';
  recent.forEach(song => rowWrap.appendChild(makeSongRow(song, true)));
  recentEl.appendChild(rowWrap);
}

function renderSearch(container) {
  container.innerHTML = `
    <h1>Search</h1>
    <p style="color:var(--fg2);margin-bottom:16px">Search YouTube for music. Results can be downloaded or played if already in library.</p>
    <div id="search-results" class="grid"></div>
  `;
  // The topbar search input is live-wired below
}

async function renderLibrary(container) {
  container.innerHTML = `<h1>Your Library</h1><div id="lib-list" class="song-list"></div>`;
  const list = $('#lib-list', container);
  const songs = await callApi('get_library') || [];
  if (!songs.length) {
    list.innerHTML = `<div class="empty-state"><div class="big">📚</div><p>No songs yet. Use Search to find and download music.</p></div>`;
    return;
  }
  songs.forEach(s => list.appendChild(makeSongRow(s, true)));
}

function renderPlaylistView(name, container) {
  container.innerHTML = `
    <div style="display:flex;align-items:center;gap:12px;margin-bottom:12px">
      <button id="back-to-lib" class="icon-btn" style="font-size:18px">←</button>
      <h1 style="margin:0">${escapeHtml(name)}</h1>
    </div>
    <div id="pl-list" class="song-list"></div>
  `;
  $('#back-to-lib', container).onclick = () => showView('library');

  (async () => {
    const pls = await callApi('get_playlists') || {};
    const pl = pls[name];
    const listEl = $('#pl-list', container);
    if (!pl || !pl.songs || !pl.songs.length) {
      listEl.innerHTML = `<div class="empty-state">This playlist is empty.</div>`;
      return;
    }
    for (const sid of pl.songs) {
      const meta = await callApi('get_song', sid);
      if (meta) listEl.appendChild(makeSongRow(meta, true));
    }
  })();
}

// ---------- Song Row / Card ----------
function makeSongRow(song, showActions = true) {
  const row = document.createElement('div');
  row.className = 'song-row';
  const id = song.id || song.video_id;
  const isDownloaded = !!song.file;

  row.innerHTML = `
    <div class="thumb">
      ${song.thumbnail ? `<img src="${escapeHtml(song.thumbnail)}" alt="">` : '♪'}
    </div>
    <div class="meta">
      <div class="title">${escapeHtml(song.title)}</div>
      <div class="artist">${escapeHtml(song.artist)}</div>
    </div>
    <div class="duration">${song.duration || ''}</div>
    <div class="actions"></div>
  `;

  const actions = row.querySelector('.actions');

  // Play / Download
  if (isDownloaded) {
    const play = document.createElement('button');
    play.className = 'btn play';
    play.textContent = '▶';
    play.title = 'Play';
    play.onclick = (e) => { e.stopPropagation(); playSong(id); };
    actions.appendChild(play);
  } else {
    const dl = document.createElement('button');
    dl.className = 'btn';
    dl.textContent = '⬇';
    dl.title = 'Download';
    dl.onclick = (e) => { e.stopPropagation(); startDownload(song, dl, row); };
    actions.appendChild(dl);
  }

  // Like
  const heart = document.createElement('button');
  heart.className = 'btn heart' + (song.liked ? ' liked' : '');
  heart.textContent = song.liked ? '♥' : '♡';
  heart.onclick = async (e) => {
    e.stopPropagation();
    const r = await callApi('like', id);
    if (r) {
      song.liked = r.liked;
      heart.textContent = song.liked ? '♥' : '♡';
      heart.classList.toggle('liked', song.liked);
    }
  };
  actions.appendChild(heart);

  // YouTube
  const yt = document.createElement('button');
  yt.className = 'btn';
  yt.textContent = '↗';
  yt.title = 'Open on YouTube';
  yt.onclick = (e) => {
    e.stopPropagation();
    const vid = id;
    window.open(`https://youtu.be/${vid}`, '_blank');
  };
  actions.appendChild(yt);

  // Playlist +
  if (isDownloaded) {
    const plus = document.createElement('button');
    plus.className = 'btn';
    plus.textContent = '⊕';
    plus.title = 'Add to playlist';
    plus.onclick = async (e) => {
      e.stopPropagation();
      await showAddToPlaylist(song, plus);
    };
    actions.appendChild(plus);
  }

  // Delete (only if downloaded)
  if (isDownloaded) {
    const del = document.createElement('button');
    del.className = 'btn';
    del.textContent = '🗑';
    del.title = 'Remove from library';
    del.onclick = async (e) => {
      e.stopPropagation();
      if (!confirm('Remove this song from library?')) return;
      await callApi('delete_song', id);
      row.remove();
      toast('Removed');
    };
    actions.appendChild(del);
  }

  row.onclick = () => {
    if (isDownloaded) playSong(id);
    else toast('Download first to play');
  };

  return row;
}

function makeProgressBar(onComplete) {
  const wrap = document.createElement('div');
  wrap.className = 'download-progress';
  wrap.innerHTML = `
    <div class="progress-bar-small"><div class="progress-fill-small"></div></div>
    <div class="prog-text">0%</div>
  `;
  const fill = wrap.querySelector('.progress-fill-small');
  const txt = wrap.querySelector('.prog-text');
  wrap.update = (p, s) => {
    fill.style.width = `${p}%`;
    txt.textContent = s ? `${p}% ${s}` : `${p}%`;
    if (p >= 100 && onComplete) onComplete();
  };
  return wrap;
}

async function startDownload(videoData, btnEl, rowEl) {
  btnEl.disabled = true;
  btnEl.textContent = '...';

  const progWrap = makeProgressBar(() => {
    // on done, refresh the row area
    setTimeout(() => {
      if (currentView === 'search') {
        // leave it - user can see it in library
      } else {
        showView(currentView);
      }
    }, 420);
  });

  const actions = rowEl.querySelector('.actions');
  actions.innerHTML = '';
  actions.appendChild(progWrap);

  const res = await callApi('start_download', videoData);
  if (!res || !res.ok) {
    toast('Download failed to start');
    showView(currentView);
    return;
  }

  // Poll progress as fallback (in case JS events miss)
  const vid = res.vid;
  let done = false;
  const iv = setInterval(async () => {
    if (done) return;
    const p = await callApi('dl_progress', vid);
    if (p && p.p != null) {
      progWrap.update(p.p, p.s);
      if (p.p >= 100) {
        done = true;
        clearInterval(iv);
      }
    }
  }, 650);

  // The python side will also call window.onDlProgress / onDlDone via evaluate_js
}

// Global handlers called by Python via evaluate_js
window.onDlProgress = function (data) {
  // Could target specific row by data.id but for simplicity we rely on the inline progress created above + polling
  console.log('dl progress', data);
};
window.onDlDone = function (meta) {
  toast(`Downloaded: ${meta.title}`);
  if (currentView === 'library' || currentView === 'home') {
    showView(currentView);
  }
};
window.onDlErr = function (d) {
  toast('Download error: ' + (d.err || 'unknown'));
};

window.onNowPlaying = function (meta) {
  updatePlayerBar(meta, true);
  // auto open now playing? optional - user clicks the expand button
};
window.onPlayerFinish = function () {
  const pb = $('#play-btn');
  if (pb) pb.textContent = '▶';
  playerState.playing = false;
};
window.onPlayerStop = function () {
  resetPlayerBar();
};

window.applyAccent = function (color) {
  setAccent(color);
};

// ---------- Playback ----------
async function playSong(sid) {
  const r = await callApi('play', sid);
  if (r && r.ok) {
    updatePlayerBar(r.meta, true);
    startStatusPolling();
  } else {
    toast('Could not play');
  }
}

function updatePlayerBar(meta, forcePlay = false) {
  if (!meta) return;
  playerState.meta = meta;

  $('#pb-title').textContent = meta.title || 'Unknown';
  $('#pb-artist').textContent = meta.artist || '';

  const art = $('#pb-art');
  art.innerHTML = meta.thumbnail
    ? `<img src="${escapeHtml(meta.thumbnail)}" alt="art">`
    : '<div class="pb-art-placeholder">♪</div>';

  const pb = $('#play-btn');
  pb.textContent = forcePlay ? '⏸' : (playerState.paused ? '▶' : '⏸');

  $('#time-total').textContent = meta.duration || '0:00';

  // like state
  const likeBtn = $('#pb-like');
  likeBtn.textContent = meta.liked ? '♥' : '♡';
  likeBtn.classList.toggle('liked', !!meta.liked);
  likeBtn.onclick = async () => {
    const res = await callApi('like', meta.id || meta.video_id);
    if (res) {
      meta.liked = res.liked;
      likeBtn.textContent = meta.liked ? '♥' : '♡';
      likeBtn.classList.toggle('liked', meta.liked);
    }
  };

  // clicking art/title opens now playing
  const openNP = () => openNowPlaying(meta);
  art.onclick = openNP;
  $('#pb-title').onclick = openNP;
}

function resetPlayerBar() {
  $('#pb-title').textContent = 'Not playing';
  $('#pb-artist').textContent = '';
  $('#pb-art').innerHTML = '<div class="pb-art-placeholder">♪</div>';
  $('#play-btn').textContent = '▶';
  $('#time-current').textContent = '0:00';
  $('#time-total').textContent = '0:00';
  $('#progress-fill').style.width = '0%';
  playerState = { playing: false, paused: false, pos: 0, dur: 0, meta: null };
}

async function togglePlayPause() {
  if (!playerState.meta) return;
  const s = await callApi('pause');
  if (s) {
    playerState = { ...playerState, ...s };
    const pb = $('#play-btn');
    pb.textContent = s.paused ? '▶' : '⏸';
    updateProgressUI(s.pos, s.dur);
  }
}

function updateProgressUI(pos, dur) {
  $('#time-current').textContent = fmtTime(pos);
  if (dur) $('#time-total').textContent = fmtTime(dur);
  const pct = dur ? Math.min(100, (pos / dur) * 100) : 0;
  $('#progress-fill').style.width = `${pct}%`;
  $('#progress-thumb').style.left = `${pct}%`;
}

function startStatusPolling() {
  if (pollTimer) clearInterval(pollTimer);
  pollTimer = setInterval(async () => {
    const s = await callApi('status');
    if (!s) return;
    playerState = { ...playerState, ...s };
    const pb = $('#play-btn');
    if (pb) pb.textContent = s.paused ? '▶' : (s.playing ? '⏸' : '▶');

    if (s.meta) {
      $('#pb-title').textContent = s.meta.title || '';
      $('#pb-artist').textContent = s.meta.artist || '';
    }
    updateProgressUI(s.pos, s.dur);

    // live lyrics highlight if modal open
    if (s.playing && !s.paused && window.currentLyrics && window.npModalOpen) {
      highlightLyricLine(s.pos);
    }

    if (!s.playing && pollTimer) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
  }, 420);
}

// Progress bar scrubbing (best effort)
function initProgressBar() {
  const bar = $('#progress-container');
  if (!bar) return;
  bar.onclick = async (e) => {
    if (!playerState.dur) return;
    const rect = bar.getBoundingClientRect();
    const frac = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const sec = Math.floor(frac * playerState.dur);
    await callApi('seek', sec);
    // update UI immediately
    updateProgressUI(sec, playerState.dur);
  };
}

// ---------- Now Playing Modal + Lyrics ----------
let lyricsData = null;

async function openNowPlaying(meta) {
  const modal = $('#now-playing-modal');
  if (!modal) return;
  modal.classList.remove('hidden');
  window.npModalOpen = true;

  $('#np-title').textContent = meta.title || '';
  $('#np-artist').textContent = meta.artist || '';

  const artBox = $('#np-artwork');
  artBox.innerHTML = meta.thumbnail
    ? `<img src="${escapeHtml(meta.thumbnail)}" style="width:100%;height:100%;object-fit:cover">`
    : '<div class="artwork-placeholder">♪</div>';

  // tabs
  const lyricsPane = $('#np-lyrics');
  const infoPane = $('#np-info-panel');
  $$('.np-tab').forEach(t => {
    t.classList.toggle('active', t.dataset.tab === 'lyrics');
    t.onclick = () => {
      $$('.np-tab').forEach(x => x.classList.remove('active'));
      t.classList.add('active');
      if (t.dataset.tab === 'lyrics') {
        lyricsPane.classList.remove('hidden');
        infoPane.classList.add('hidden');
      } else {
        lyricsPane.classList.add('hidden');
        infoPane.classList.remove('hidden');
      }
    };
  });

  lyricsPane.innerHTML = '<div style="color:var(--dim)">Loading lyrics…</div>';
  lyricsData = await callApi('lyrics', meta.title, meta.artist) || { plain: null, synced: [] };

  if (lyricsData.synced && lyricsData.synced.length) {
    lyricsPane.innerHTML = '';
    lyricsData.synced.forEach((line, idx) => {
      const div = document.createElement('div');
      div.className = 'line';
      div.dataset.time = line[0];
      div.textContent = line[1] || '';
      lyricsPane.appendChild(div);
    });
  } else if (lyricsData.plain) {
    lyricsPane.innerHTML = `<pre style="white-space:pre-wrap;font-family:inherit;line-height:1.7">${escapeHtml(lyricsData.plain)}</pre>`;
  } else {
    lyricsPane.innerHTML = '<div style="color:var(--dim)">No lyrics found.</div>';
  }

  infoPane.innerHTML = `
    <div><strong>Duration</strong><br>${meta.duration || '—'}</div>
    <div style="margin-top:10px"><strong>Plays</strong><br>${meta.play_count || 0}</div>
    <div style="margin-top:10px"><strong>Downloaded</strong><br>${meta.downloaded_at ? new Date(meta.downloaded_at).toLocaleDateString() : '—'}</div>
  `;

  $('#np-close').onclick = () => {
    modal.classList.add('hidden');
    window.npModalOpen = false;
  };
}

function highlightLyricLine(currentSec) {
  const lines = $$('#np-lyrics .line');
  if (!lines.length) return;
  let activeIdx = -1;
  for (let i = 0; i < lines.length; i++) {
    const t = parseFloat(lines[i].dataset.time || '0');
    if (t <= currentSec) activeIdx = i;
    else break;
  }
  lines.forEach((l, i) => l.classList.toggle('active', i === activeIdx));
  if (activeIdx >= 0) lines[activeIdx].scrollIntoView({ block: 'center', behavior: 'smooth' });
}

// ---------- Add to Playlist Popover ----------
async function showAddToPlaylist(song, anchor) {
  const id = song.id || song.video_id;
  // Simple implementation: prompt for new or pick from list
  const pls = await callApi('get_playlists') || {};
  const names = Object.keys(pls).filter(n => n !== 'Liked Songs');

  const menu = document.createElement('div');
  menu.style.cssText = 'position:fixed;background:var(--card);border:1px solid #222;border-radius:8px;padding:6px 0;box-shadow:0 8px 30px rgba(0,0,0,.6);z-index:9999;min-width:180px';
  menu.innerHTML = `<div style="padding:6px 14px;font-size:12px;color:var(--dim)">Add to playlist</div>`;

  const addNew = document.createElement('div');
  addNew.style.cssText = 'padding:8px 14px;cursor:pointer';
  addNew.textContent = '+ New playlist…';
  addNew.onclick = async () => {
    const name = prompt('Playlist name:');
    if (name) {
      await callApi('new_playlist', name);
      await callApi('add_to_playlist', name, id);
      toast('Added to ' + name);
    }
    menu.remove();
  };
  menu.appendChild(addNew);

  names.forEach(n => {
    const row = document.createElement('div');
    row.style.cssText = 'padding:8px 14px;cursor:pointer';
    row.textContent = n;
    row.onclick = async () => {
      await callApi('add_to_playlist', n, id);
      toast('Added to ' + n);
      menu.remove();
    };
    menu.appendChild(row);
  });

  document.body.appendChild(menu);
  const r = anchor.getBoundingClientRect();
  menu.style.left = (r.left - 20) + 'px';
  menu.style.top = (r.bottom + 6) + 'px';

  const close = (e) => { if (!menu.contains(e.target)) { menu.remove(); document.removeEventListener('click', close, true); } };
  setTimeout(() => document.addEventListener('click', close, true), 10);
}

// ---------- Settings ----------
function openSettings() {
  const modal = document.createElement('div');
  modal.className = 'modal';
  modal.innerHTML = `
    <div class="modal-backdrop"></div>
    <div class="modal-content settings-modal">
      <div class="settings-content">
        <h2 style="margin-top:0">Settings</h2>

        <div class="setting-row">
          <label>Accent color</label>
          <div class="swatches">
            ${['#1DB954','#E91E63','#FF9800','#2196F3','#9C27B0','#00BCD4'].map(c => `<div class="swatch" data-col="${c}" style="background:${c}"></div>`).join('')}
            <input type="text" class="hex-input" id="hex-col" value="${accentColor}" style="margin-left:8px">
          </div>
        </div>

        <div class="setting-row">
          <label>Compress songs after (days)</label>
          <input type="number" id="compress-days" min="7" max="365" value="30" style="width:90px;background:var(--hover);border:1px solid #333;color:var(--fg);padding:6px 8px;border-radius:6px">
        </div>

        <div style="display:flex;gap:10px;margin-top:18px">
          <button id="save-settings" class="search-go">Save</button>
          <button id="compress-now" style="background:var(--hover);color:var(--fg);border:none;padding:0 16px;border-radius:50px">Compress old now</button>
          <button id="close-settings" style="background:transparent;color:var(--fg2);border:none">Close</button>
        </div>
      </div>
    </div>
  `;
  document.body.appendChild(modal);

  // load current
  (async () => {
    const s = await callApi('get_settings') || {};
    if (s.compress_days) $('#compress-days', modal).value = s.compress_days;
    if (s.accent_color) {
      $('#hex-col', modal).value = s.accent_color;
      setAccent(s.accent_color);
    }
  })();

  // swatches
  $$('.swatch', modal).forEach(sw => {
    sw.onclick = () => {
      const col = sw.dataset.col;
      $('#hex-col', modal).value = col;
      setAccent(col);
    };
  });

  $('#hex-col', modal).oninput = (e) => setAccent(e.target.value);

  $('#save-settings', modal).onclick = async () => {
    const patch = {
      accent_color: $('#hex-col', modal).value,
      compress_days: parseInt($('#compress-days', modal).value, 10) || 30
    };
    await callApi('set_settings', patch);
    toast('Settings saved');
    modal.remove();
  };

  $('#compress-now', modal).onclick = async () => {
    const r = await callApi('compress_old');
    toast(r ? `Compressed ${r.done} track(s)` : 'Nothing to compress');
  };

  $('#close-settings', modal).onclick = () => modal.remove();
  modal.querySelector('.modal-backdrop').onclick = () => modal.remove();
}

// ---------- Sidebar + Top level wiring ----------
function initSidebar() {
  $$('#sidebar .nav-item[data-view]').forEach(btn => {
    btn.onclick = () => showView(btn.dataset.view);
  });

  $('#create-playlist-btn').onclick = async () => {
    const name = prompt('New playlist name:');
    if (!name) return;
    const r = await callApi('new_playlist', name);
    if (r && r.ok) {
      toast('Playlist created');
      showView('library');
    }
  };

  $('#compress-btn').onclick = async () => {
    const r = await callApi('compress_old');
    toast(r ? `Compressed ${r.done} track(s)` : 'Done');
  };

  $('#settings-btn').onclick = openSettings;
}

function initTopbar() {
  const input = $('#search-input');
  const go = $('#search-btn');

  const run = () => {
    const q = input.value.trim();
    if (!q) return;
    showView('search');
    doSearch(q);
  };

  go.onclick = run;
  input.addEventListener('keydown', e => { if (e.key === 'Enter') run(); });

  // back button just resets to home for simplicity
  $('#back-btn').onclick = () => showView('home');
}

async function doSearch(q) {
  const container = $('#content');
  const resBox = $('#search-results', container) || container;
  resBox.innerHTML = '<div style="color:var(--dim);padding:20px">Searching…</div>';

  const results = await callApi('search', q);
  resBox.innerHTML = '';
  if (!results || results.error) {
    resBox.innerHTML = `<div class="empty-state">Search error: ${escapeHtml((results && results.error) || 'failed')}</div>`;
    return;
  }
  if (!results.length) {
    resBox.innerHTML = `<div class="empty-state">No results for “${escapeHtml(q)}”.</div>`;
    return;
  }

  // also fetch library ids to show play vs download
  const lib = await callApi('get_library') || [];
  const have = new Set(lib.map(s => s.id || s.video_id));

  results.forEach(r => {
    r.file = have.has(r.id) ? 'local' : null; // mark as "downloaded" for row renderer
    const row = makeSongRow(r, true);
    resBox.appendChild(row);
  });
}

// ---------- Player bar controls ----------
function initPlayerBar() {
  $('#play-btn').onclick = togglePlayPause;
  $('#prev-btn').onclick = () => toast('Previous not implemented in MVP');
  $('#next-btn').onclick = () => toast('Next not implemented in MVP');
  $('#shuffle-btn').onclick = () => toast('Shuffle coming soon');
  $('#repeat-btn').onclick = () => toast('Repeat coming soon');

  $('#np-open-btn').onclick = () => {
    if (playerState.meta) openNowPlaying(playerState.meta);
    else toast('Nothing playing');
  };

  const vol = $('#volume-slider');
  vol.oninput = () => callApi('volume', vol.value);
  vol.value = 75;

  initProgressBar();
}

// ---------- Boot ----------
async function boot() {
  if (!api) {
    document.body.innerHTML = '<div style="padding:40px;color:#ccc">This UI requires the Melodify desktop app (pywebview). Open via melodifywebview.py</div>';
    return;
  }

  // initial accent
  const info = await callApi('get_info') || {};
  if (info.accent) setAccent(info.accent);

  // load saved settings accent
  const s = await callApi('get_settings') || {};
  if (s.accent_color) setAccent(s.accent_color);

  initSidebar();
  initTopbar();
  initPlayerBar();

  // default view
  showView('home');

  // prime status in case something is playing from previous session (rare)
  const st = await callApi('status');
  if (st && st.playing && st.meta) {
    updatePlayerBar(st.meta);
    startStatusPolling();
  }

  // keyboard
  document.addEventListener('keydown', e => {
    if (e.key === ' ' && document.activeElement.tagName !== 'INPUT') {
      e.preventDefault();
      togglePlayPause();
    }
    if (e.key.toLowerCase() === 's' && e.ctrlKey) {
      e.preventDefault();
      showView('search');
      $('#search-input').focus();
    }
  });

  // expose a couple helpers for debugging
  window.Melodify = { api, showView, playSong };
  console.log('%c[Melodify] Web UI ready', 'color:#1DB954');
}

window.addEventListener('pywebviewready', boot);
// Also try immediate in case the event already fired
if (document.readyState === 'complete' || document.readyState === 'interactive') {
  setTimeout(boot, 40);
} else {
  window.addEventListener('DOMContentLoaded', () => setTimeout(boot, 40));
}
