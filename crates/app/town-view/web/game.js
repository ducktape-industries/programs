/* Town's page draws Rust poses. It contains no movement integrator, physics,
   collision, network-session client, chat API or authority clock. */
(() => {
  'use strict';
  const ENDPOINT = 'wss://town.ducktape.invalid/presentation/v1';
  const art = window.TOWN_ART;
  const held = new Set(), sources = new Map();
  const padButtons = [...document.querySelectorAll('#walkpad [data-direction]')];
  const reconnect = document.querySelector('#reconnect');
  const NO_VIEW = 'No Town view connection. This page alone is a visual preview; walking and conversations need the app’s Rust bridge.';
  const status = document.querySelector('#status');
  const dialogue = document.querySelector('#dialogue');
  const choices = document.querySelector('#choices');
  const told = document.querySelector('#told');
  const STEP = 64;
  let socket, state = null, scene = null, menuKey = '';
  let hostReady = false;
  const NAMED = new Map([
    ['ArrowUp', 'up'], ['ArrowDown', 'down'], ['ArrowLeft', 'left'], ['ArrowRight', 'right'],
    [' ', 'space'], ['Enter', 'enter'], ['Backspace', 'backspace'], ['Delete', 'delete'],
    ['Home', 'home'], ['End', 'end'], ['PageUp', 'pageup'], ['PageDown', 'pagedown'],
  ]);
  // The key as the view names it: what it writes, or its place where the layout writes no Latin.
  function named(event) {
    const writes = /^[!-~]$/.test(event.key) ? event.key : event.code.replace(/^(Key|Digit)/, '');
    return NAMED.get(event.key) ?? writes.toLowerCase();
  }
  // What the view hears by this press: a way to walk, or 'talk'.
  function asked(event) {
    const key = named(event);
    const shift = event.shiftKey && !/^[^a-z]$/.test(key);
    const isIt = press => press.key === key && press.shift === shift && press.ctrl === event.ctrlKey
      && press.alt === event.altKey && press.meta === event.metaKey;
    return state?.keys.find(heard => heard.keys.some(isIt))?.does;
  }
  function said(does) {
    return state.keys.find(heard => heard.does === does)?.keys.map(press => press.said) ?? [];
  }
  // 'W A S D / ↑ ← ↓ →': the first key of each way, then the second.
  function walks() {
    const ways = ['up', 'left', 'down', 'right'].map(said);
    const sets = Math.max(...ways.map(way => way.length));
    return Array.from({length: sets}, (_, set) => ways.flatMap(way => way[set] ?? []).join(' ')).join(' / ');
  }
  function helps() {
    if (state.touch) return 'Hold a direction · tap Talk near an agent';
    const [talk] = said('talk');
    return [walks(), talk && `${talk} talk`, 'Esc dismiss'].filter(Boolean).join(' · ');
  }
  function invites() {
    const ways = state.touch ? 'Hold a direction' : walks();
    return ways ? `${ways} to walk · approach an agent` : 'Approach an agent';
  }
  function send(message) {
    if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
  }
  function scoped(kind, fields = {}) {
    if (state && hostReady) send({kind, scope: state.scope, ...fields});
  }
  function paintHeld() {
    for (const button of padButtons) button.dataset.held = held.has(button.dataset.direction);
  }
  function clearHeld() { sources.clear(); held.clear(); paintHeld(); }
  function press(source, key) {
    if (!hostReady || !state?.ready || sources.has(source)) return;
    sources.set(source, key);
    if (!held.has(key)) { held.add(key); scoped('key', {key, down: true, repeated: false}); }
    paintHeld();
  }
  function lift(source) {
    const key = sources.get(source);
    if (!key) return;
    sources.delete(source);
    if (![...sources.values()].includes(key)) {
      held.delete(key); scoped('key', {key, down: false, repeated: false});
    }
    paintHeld();
  }
  function release() {
    clearHeld();
    scoped('blur');
  }
  function unavailable(message) {
    clearHeld();
    hostReady = false;
    reconnect.hidden = false;
    reconnect.textContent = 'Retry connection';
    status.textContent = message;
    document.body.classList.add('unavailable');
    dialogue.hidden = true;
  }
  function connect(replace = false) {
    if (socket && socket.readyState < WebSocket.CLOSING) {
      if (!replace) return;
      socket.close();
    }
    unavailable('Visual preview · connecting to the Town view for controls…');
    let nextSocket;
    try { nextSocket = new WebSocket(ENDPOINT); }
    catch { unavailable(NO_VIEW); return; }
    socket = nextSocket;
    nextSocket.onopen = () => { if (socket === nextSocket) send({kind: 'ready', version: 1}); };
    nextSocket.onclose = () => { if (socket === nextSocket) unavailable(state ? 'Town view disconnected · controls stopped' : NO_VIEW); };
    nextSocket.onerror = () => { if (socket === nextSocket) unavailable(NO_VIEW); };
    nextSocket.onmessage = event => {
      if (socket !== nextSocket) return;
      let next;
      try { next = JSON.parse(event.data); } catch { return; }
      if (next.kind !== 'scene' || next.version !== 1 || typeof next.scope !== 'string'
          || !Array.isArray(next.players) || next.players.length > 256
          || !Array.isArray(next.residents) || next.residents.length > 256
          || !Array.isArray(next.keys)) return;
      if (state?.scope !== next.scope || !next.ready) clearHeld();
      state = next;
      hostReady = true;
      document.body.classList.toggle('unavailable', !state.ready);
      document.body.classList.toggle('touch-controls', Boolean(state.touch));
      reconnect.hidden = state.ready || !state.retry;
      reconnect.textContent = 'Reconnect to Town';
      document.querySelector('#controls-help').textContent = helps();
      status.textContent = state.ready ? invites() : state.status;
      scene?.project(state);
      drawDialogue();
      tell();
    };
  }
  function steps(by, before, after) {
    const count = Math.round(Math.abs(by) / STEP);
    return count ? [`${count} ${count === 1 ? 'step' : 'steps'} ${by < 0 ? before : after}`] : [];
  }
  // Said once the walker stands, for someone who does not see the field: who answers here, or the
  // way to the nearest agent.
  function whereabouts() {
    const {players, residents, dialogue: here, me, ready, touch} = state;
    const walker = players.find(pose => pose.id === me);
    if (!ready || !walker || walker.moving) return null;
    if (here) {
      const [talk] = said('talk');
      const talks = here.choices.length && !touch && talk ? ` Press ${talk} to talk.` : '';
      return `${here.name} is here. ${here.text}${talks}`;
    }
    let near = null;
    for (const {name, x, y} of residents) {
      const [across, down] = [x - walker.x, y - walker.y];
      const far = Math.hypot(across, down);
      if (!near || far < near.far) near = {name, across, down, far};
    }
    if (!near) return 'No agent is in the village.';
    const way = [...steps(near.across, 'left', 'right'), ...steps(near.down, 'up', 'down')];
    return `Nearest agent: ${near.name}, ${way.join(' and ') || 'right beside you'}.`;
  }
  function tell() {
    const words = whereabouts();
    if (words && words !== told.textContent) told.textContent = words;
  }
  function talk(choice) {
    release();
    scoped('talk', {action: choice.id});
  }
  function drawDialogue() {
    const d = state?.ready ? state.dialogue : null;
    const [talks] = d ? said('talk') : [];
    const key = JSON.stringify([d, talks]);
    dialogue.hidden = !d;
    if (key === menuKey) return;
    menuKey = key;
    choices.replaceChildren();
    if (!d) return;
    document.querySelector('#speaker').textContent = d.name;
    document.querySelector('#speech').textContent = d.text;
    document.querySelector('#portrait').style.backgroundImage = `url(${art.resident})`;
    for (const [index, choice] of d.choices.entries()) {
      const button = document.createElement('button');
      button.textContent = index === 0 && talks ? `${choice.label}  [${talks}]` : choice.label;
      button.addEventListener('click', () => talk(choice));
      choices.append(button);
    }
  }
  document.addEventListener('keydown', event => {
    if (/^(INPUT|TEXTAREA|SELECT)$/.test(event.target.tagName)) return;
    if (event.code === 'Escape') {
      event.preventDefault(); release(); scoped('dismiss'); return;
    }
    const does = asked(event);
    if (!does) {
      if (event.ctrlKey || event.metaKey || event.altKey) release();
      return;
    }
    event.preventDefault();
    if (event.repeat) return;
    if (does !== 'talk') { press('keyboard:' + event.code, does); return; }
    const choice = state.ready && state.dialogue?.choices[0];
    if (choice) talk(choice);
  });
  document.addEventListener('keyup', event => {
    const source = 'keyboard:' + event.code;
    if (!sources.has(source)) return;
    event.preventDefault();
    lift(source);
  });
  for (const button of padButtons) {
    button.addEventListener('pointerdown', event => {
      event.preventDefault();
      if (!hostReady || !state?.ready) return;
      button.setPointerCapture(event.pointerId);
      press('pointer:' + event.pointerId, button.dataset.direction);
    });
    for (const kind of ['pointerup', 'pointercancel', 'lostpointercapture']) {
      button.addEventListener(kind, event => lift('pointer:' + event.pointerId));
    }
    button.addEventListener('keydown', event => {
      if (!['Space', 'Enter'].includes(event.code)) return;
      event.preventDefault();
      if (!event.repeat) press('pad-key:' + event.code, button.dataset.direction);
    });
    button.addEventListener('keyup', event => {
      if (['Space', 'Enter'].includes(event.code)) lift('pad-key:' + event.code);
    });
    button.addEventListener('blur', () => { lift('pad-key:Space'); lift('pad-key:Enter'); });
  }
  window.addEventListener('blur', release);
  window.addEventListener('pagehide', release);
  document.addEventListener('visibilitychange', () => { if (document.hidden) release(); });
  document.querySelector('#dismiss').addEventListener('click', () => { release(); scoped('dismiss'); });
  document.querySelector('#reconnect').addEventListener('click', () => {
    release();
    if (hostReady) scoped('retry'); else connect(true);
  });

  class Village extends Phaser.Scene {
    preload() {
      this.cache.tilemap.add('village', {format: Phaser.Tilemaps.Formats.TILED_JSON, data: art.map});
      for (const tiles of art.tilesets) this.load.image(tiles.name, tiles.image);
      this.load.spritesheet('walker', art.walker, {frameWidth: 16, frameHeight: 16});
      this.load.spritesheet('resident', art.resident, {frameWidth: 16, frameHeight: 16});
    }
    create() {
      const map = this.make.tilemap({key: 'village'});
      // Art coordinates are Tiled's 16px grid, drawn at the SAME integer scale
      // as the characters. Rust's world stays 1920x1280 with feet coordinates.
      const scale = 4;
      if (map.widthInPixels * scale !== 1920 || map.heightInPixels * scale !== 1280) {
        unavailable('Map dimensions do not match the Rust world.'); return;
      }
      const tilesets = art.tilesets.map(t => map.addTilesetImage(t.name, t.name));
      for (const layer of map.layers) {
        map.createLayer(layer.name, tilesets, 0, 0).setScale(scale).setDepth(-1000);
      }
      this.cameras.main.setBounds(0, 0, 1920, 1280).setRoundPixels(true);
      this.cameras.main.centerOn(960, 640);
      this.actors = new Map();
      this.residents = new Map();
      scene = this;
      if (state) this.project(state);
    }
    project(packet) {
      const live = new Set();
      const columns = {down: 0, up: 1, left: 2, right: 3};
      for (const pose of packet.players) {
        if (!Number.isFinite(pose.x) || !Number.isFinite(pose.y) || !(pose.facing in columns)) continue;
        live.add(pose.id);
        let actor = this.actors.get(pose.id);
        if (!actor) {
          actor = this.add.sprite(0, 0, 'walker', 0).setOrigin(0.5, 1).setScale(4);
          this.actors.set(pose.id, actor);
        }
        // No delta*time, velocity, tween or collision here. Each coordinate
        // and gait frame is the latest Rust projection, including corrections.
        const row = pose.moving ? pose.frame % 4 : 0;
        actor.setPosition(pose.x, pose.y).setFrame(row * 4 + columns[pose.facing])
          .setDepth(pose.y).setAlpha(packet.ready ? 1 : 0.55);
        if (pose.id === packet.me) this.cameras.main.centerOn(pose.x, pose.y);
      }
      for (const [id, actor] of this.actors) {
        if (!live.has(id)) { actor.destroy(); this.actors.delete(id); }
      }
      // Every resident Rust projects; Rust alone decides who is near and answers.
      const placed = new Set();
      for (const r of packet.residents) {
        if (typeof r.id !== 'string' || typeof r.name !== 'string'
            || !Number.isFinite(r.x) || !Number.isFinite(r.y)) continue;
        placed.add(r.id);
        let figure = this.residents.get(r.id);
        if (!figure) {
          figure = {
            sprite: this.add.sprite(0, 0, 'resident', 0).setOrigin(0.5, 1).setScale(4),
            label: this.add.text(0, 0, '', {fontFamily: 'system-ui', fontSize: '13px', color: '#fff6de',
              backgroundColor: '#25342edb', padding: {x: 9, y: 4}}).setOrigin(0.5, 1),
          };
          this.residents.set(r.id, figure);
        }
        figure.sprite.setPosition(r.x, r.y).setDepth(r.y);
        figure.label.setPosition(r.x, r.y - 66).setText(r.name).setDepth(r.y + 0.1);
      }
      for (const [id, figure] of this.residents) {
        if (!placed.has(id)) { figure.sprite.destroy(); figure.label.destroy(); this.residents.delete(id); }
      }
    }
  }
  if (!window.Phaser) { unavailable('The Phaser runtime could not load.'); return; }
  new Phaser.Game({
    type: Phaser.AUTO, parent: 'game', backgroundColor: '#708d51', pixelArt: true, roundPixels: true,
    scale: {mode: Phaser.Scale.RESIZE, autoCenter: Phaser.Scale.CENTER_BOTH},
    render: {antialias: false, roundPixels: true}, scene: Village,
    // Deliberately no physics configuration or plugin.
  });
  connect();
})();
