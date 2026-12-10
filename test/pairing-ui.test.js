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

test('QR pairing keeps waiting while connecting and selects a verified online device', async () => {
  const renderCalls = [];
  const state = {
    mirroringActive: false,
    selectedDeviceId: 'other-phone',
    devices: [{ id: 'online-phone', status: 'device' }]
  };
  let stopped = 0;
  const button = { disabled: true };
  const mod = {
    qrPairingStatus: {},
    qrPairingPanel: { classList: { toggle: () => {} }, contains: () => false },
    qrPairingImage: { parentElement: { classList: { toggle: () => {} } } },
    btnQrPair: button,
    btnStep4Mirror: { classList: { toggle: () => {} } },
    step4ConnectionStatus: {},
    step4DeviceId: null,
    liveUpdateInProgress: false,
    mirrorStartPending: false,
    turningOff: false,
    connectIp: { value: '' },
    connectPort: { value: '51234', focus: () => { mod.portFocused = true; } },
    document: { body: {}, activeElement: button },
    btnQrCancel: { classList: { add: () => {} } },
    stopQrPairingPoll: () => { stopped++; },
    refreshStatus: async () => {},
    appState: state,
    qrPairingSessionId: 'current-qr',
    renderDevicesList: value => renderCalls.push(value),
    showToast: () => {}
  };
  vm.createContext(mod);
  vm.runInContext(qrSource, mod);
  mod.renderQrPairingSession({ id: 'current-qr', status: 'connecting', message: 'Connecting…' });
  assert.equal(stopped, 0);
  assert.equal(button.disabled, true);
  assert.equal(state.selectedDeviceId, 'other-phone');
  mod.renderQrPairingSession({ id: 'current-qr', status: 'connected', deviceId: 'online-phone', message: 'Connected' });
  await Promise.resolve();
  assert.equal(stopped, 1);
  assert.equal(button.disabled, false);
  assert.equal(state.selectedDeviceId, 'online-phone');
  assert.equal(mod.step4DeviceId, 'online-phone');
  assert.equal(renderCalls.length, 1);
  mod.renderQrPairingSession({ id: 'current-qr', status: 'paired_not_connected', pairedIp: '192.168.1.45', message: 'Use Step 4' });
  assert.equal(mod.connectIp.value, '192.168.1.45');
  assert.equal(mod.connectPort.value, '');
  assert.equal(mod.portFocused, true);
  assert.equal(mod.step4DeviceId, null);
  assert.equal(mod.btnStep4Mirror.disabled, true);
  mod.renderQrPairingSession({ id: 'current-qr', status: 'paired', message: 'legacy backend output' });
  assert.match(mod.qrPairingStatus.innerText, /Wireless debugging screen/);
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
    source.slice(source.indexOf('  function updateStep4Mirroring('), source.indexOf('  function offerStep4Port(')),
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
