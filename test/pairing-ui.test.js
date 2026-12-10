const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const test = require('node:test');

// Exercise the actual dashboard handler with a stalled HTTP response, without
// waiting 35 seconds or requiring an Android device in CI.
const source = fs.readFileSync(path.join(__dirname, '../public/app.js'), 'utf8');
const handlerSource = source.slice(
  source.indexOf("  btnPair.addEventListener('click'"),
  source.indexOf('  async function connectDevice(')
);

test('a stalled pairing request recovers the button and explains the timeout', async () => {
  let click;
  let expire;
  let cleared = false;
  const messages = [];
  const btnPair = { disabled: false, addEventListener: (_, handler) => { click = handler; } };
  vm.runInNewContext(handlerSource, {
    btnPair,
    pairIp: { value: '192.168.1.50' },
    pairPort: { value: '34567' },
    pairCode: { value: '123456' },
    connectIp: { value: '' },
    AbortController,
    setTimeout: (callback, ms) => { assert.equal(ms, 35000); expire = callback; return 1; },
    clearTimeout: () => { cleared = true; },
    fetch: (_, { signal }) => new Promise((resolve, reject) => {
      signal.addEventListener('abort', () => reject(Object.assign(new Error('aborted'), { name: 'AbortError' })));
    }),
    showToast: (message) => messages.push(message),
    addTerminalLog: () => {}
  });
  const pending = click();
  assert.equal(btnPair.disabled, true);
  expire();
  await pending;
  assert.equal(btnPair.disabled, false);
  assert.equal(btnPair.innerText, 'Pair Device');
  assert.equal(cleared, true);
  assert.match(messages[0], /35 seconds/);
});

const qrSource = source.slice(
  source.indexOf('  function updateStep4Mirroring('),
  source.indexOf('  async function pollQrPairingStatus(')
);

function qrHarness({ reducedMotion = false } = {}) {
  const events = [];
  const state = {
    mirroringActive: false,
    selectedDeviceId: 'other-phone',
    devices: [{ id: 'other-phone', status: 'device' }]
  };
  const button = { disabled: true };
  const mod = {
    qrPairingStatus: {},
    qrPairingPanel: { classList: { toggle: () => {} } },
    qrPairingImage: { parentElement: { classList: { toggle: () => {} } } },
    btnQrPair: button,
    btnQrContinue: {
      addEventListener: (_, fn) => { mod.continueToStep4 = fn; },
      classList: { toggle: (_, hidden) => { mod.continueHidden = hidden; } }
    },
    btnStep4Mirror: { classList: { toggle: () => {} } },
    step4Connect: { scrollIntoView: ({ behavior, block }) => events.push(['scroll', behavior, block]) },
    step4ConnectionStatus: {},
    step4DeviceId: 'other-phone',
    liveUpdateInProgress: false,
    mirrorStartPending: false,
    turningOff: false,
    connectIp: { value: '192.168.1.1', focus: () => events.push('focus-ip') },
    connectPort: { value: '51234', focus: ({ preventScroll }) => events.push(['focus-port', preventScroll]) },
    document: { querySelector: () => ({ classList: { contains: () => false }, click: () => events.push('tab') }) },
    window: { matchMedia: () => ({ matches: reducedMotion }) },
    btnQrCancel: { classList: { add: () => {} } },
    stopQrPairingPoll: () => events.push('stop'),
    appState: state,
    qrPairingSessionId: 'current-qr',
    showToast: (_, type, { title }) => events.push(['toast', type, title])
  };
  vm.createContext(mod);
  vm.runInContext(qrSource, mod);
  return { mod, events, button };
}

test('successful QR pairing immediately fills only the IP and scrolls to the port', () => {
  const { mod, events, button } = qrHarness();
  mod.renderQrPairingSession({ id: 'current-qr', status: 'pairing', message: 'Pairing…' });
  assert.equal(button.disabled, true);
  assert.deepEqual(events, []);
  mod.renderQrPairingSession({ id: 'current-qr', status: 'paired', pairedIp: '192.168.1.45', endpoint: '192.168.1.45:51234' });
  assert.equal(button.disabled, false);
  assert.equal(mod.connectIp.value, '192.168.1.45');
  assert.equal(mod.connectPort.value, '', 'never use a stale port or the pairing port');
  assert.equal(mod.step4DeviceId, null);
  assert.equal(mod.btnStep4Mirror.disabled, true);
  assert.equal(mod.continueHidden, false);
  assert.match(mod.step4ConnectionStatus.textContent, /just the port/);
  assert.deepEqual(events, ['stop', ['toast', 'success', 'Phone Paired'], 'tab', ['scroll', 'smooth', 'center'], ['focus-port', true]]);
  mod.connectPort.value = '43003';
  mod.continueToStep4();
  assert.equal(mod.connectPort.value, '43003', 'the jump button never clears in-progress input');
});

test('a backend that does not supply the IP never reuses a stale phone address', () => {
  const { mod, events } = qrHarness({ reducedMotion: true });
  mod.renderQrPairingSession({ id: 'current-qr', status: 'paired' });
  assert.equal(mod.connectIp.value, '');
  assert.equal(mod.connectPort.value, '');
  assert.match(mod.step4ConnectionStatus.textContent, /IP and port/);
  assert.deepEqual(events.slice(-2), [['scroll', 'instant', 'center'], 'focus-ip']);
});

test('QR status cannot move the user to Step 4 after cancellation', async () => {
  const { mod } = qrHarness();
  let deliver;
  let rendered = false;
  const pollingSource = source.slice(
    source.indexOf('  async function pollQrPairingStatus('),
    source.indexOf("  btnQrPair.addEventListener('click'")
  );
  mod.fetch = () => new Promise(resolve => { deliver = resolve; });
  mod.renderQrPairingSession = () => { rendered = true; };
  vm.runInContext(pollingSource, mod);
  const poll = mod.pollQrPairingStatus();
  mod.qrPairingSessionId = null;
  deliver({ ok: true, json: async () => ({ success: true, session: { id: 'current-qr', status: 'paired', pairedIp: '192.168.1.45' } }) });
  await poll;
  assert.equal(rendered, false);
});

test('Step 4 verifies the intended phone and uses it for the mirroring shortcut', async () => {
  const mod = {
    appState: { selectedDeviceId: 'other', mirroringActive: false, devices: [{ id: 'other', status: 'device' }] },
    step4DeviceId: null,
    step4ConnectionStatus: {},
    btnStep4Mirror: { classList: { toggle: (_, hidden) => { mod.quickHidden = hidden; } } },
    btnStartMirroring: { addEventListener: () => {} },
    btnStopMirroring: { addEventListener: () => {} },
    btnConnectModern: { addEventListener: () => {} },
    btnConnectLegacy: { addEventListener: () => {} },
    connectPort: { addEventListener: () => {} },
    turningOff: false,
    liveUpdateInProgress: false,
    mirrorStartPending: false,
    addTerminalLog: () => {},
    showToast: () => {},
    saveRecentDevice: () => {},
    setTimeout: run => run(),
    renderDevicesList: () => mod.updateStep4Mirroring(),
    getDeviceDisplayNameById: id => id,
    refreshStatus: async () => {
      if (mod.phoneReady && !mod.appState.devices.some(d => d.id === '192.168.1.50:42221')) {
        mod.appState.devices.push({ id: '192.168.1.50:42221', status: 'device', name: 'Test phone' });
      }
    },
    collectMirroringSettings: () => ({ serial: mod.appState.selectedDeviceId, noAudio: true }),
    fetch: async (url, options) => {
      if (url === '/api/connect') return { json: async () => ({ success: true, deviceId: '192.168.1.50:42221' }) };
      assert.equal(url, '/api/start-scrcpy');
      mod.mirroring = JSON.parse(options.body);
      mod.appState.mirroringActive = true;
      return { json: async () => ({ success: true }) };
    }
  };
  mod.btnStep4Mirror.addEventListener = (_, handler) => { mod.quickClick = handler; };
  vm.createContext(mod);
  vm.runInContext([
    source.slice(source.indexOf('  function updateStep4Mirroring('), source.indexOf('  function goToStep4(')),
    source.slice(source.indexOf('  async function connectDevice('), source.indexOf("  btnConnectModern.addEventListener('click'")),
    source.slice(source.indexOf('  async function startMirroring('), source.indexOf("  btnStopMirroring.addEventListener('click'"))
  ].join('\n'), mod);
  mod.updateStep4Mirroring();
  assert.equal(mod.quickHidden, true);
  await mod.connectDevice('192.168.1.50', '42221', true);
  assert.equal(mod.step4DeviceId, null, 'another online device must not satisfy this connection');
  assert.match(mod.step4ConnectionStatus.textContent, /not ready/);
  mod.phoneReady = true;
  await mod.connectDevice('192.168.1.50', '42221', true);
  assert.equal(mod.step4DeviceId, '192.168.1.50:42221');
  assert.equal(mod.quickHidden, false);
  assert.equal(mod.btnStep4Mirror.disabled, false);
  mod.appState.selectedDeviceId = 'other';
  await mod.quickClick();
  assert.deepEqual(mod.mirroring, { serial: '192.168.1.50:42221', noAudio: true });
  assert.equal(mod.btnStep4Mirror.disabled, true);
});
