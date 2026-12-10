// Flect Frontend Logic

document.addEventListener('DOMContentLoaded', () => {
  // DOM Elements - Status & Download
  const statusScrcpy = document.getElementById('statusScrcpy');
  const statusAdb = document.getElementById('statusAdb');
  const statusMirroring = document.getElementById('statusMirroring');
  const downloaderSection = document.getElementById('downloaderSection');
  const connectionWizardCard = document.getElementById('connectionWizardCard');
  const discoverySummary = document.getElementById('discoverySummary');
  const discoveryList = document.getElementById('discoveryList');
  const btnDiscoveryScan = document.getElementById('btnDiscoveryScan');
  const btnDownloadScrcpy = document.getElementById('btnDownloadScrcpy');
  const downloadProgressBar = document.getElementById('downloadProgressBar');
  const downloadProgressFill = document.getElementById('downloadProgressFill');
  const downloadProgressText = document.getElementById('downloadProgressText');
  const downloadProgressBytes = document.getElementById('downloadProgressBytes');

  // DOM Elements - Tabs & Forms
  const tabButtons = document.querySelectorAll('.tab-btn');
  const tabPanes = document.querySelectorAll('.tab-pane');
  const pairIp = document.getElementById('pairIp');
  const pairPort = document.getElementById('pairPort');
  const pairCode = document.getElementById('pairCode');
  const btnPair = document.getElementById('btnPair');
  const btnQrPair = document.getElementById('btnQrPair');
  const btnQrCancel = document.getElementById('btnQrCancel');
  const qrPairingPanel = document.getElementById('qrPairingPanel');
  const qrPairingImage = document.getElementById('qrPairingImage');
  const qrPairingStatus = document.getElementById('qrPairingStatus');
  const btnQrContinue = document.getElementById('btnQrContinue');
  const step4Connect = document.getElementById('step4Connect');
  const connectIp = document.getElementById('connectIp');
  const connectPort = document.getElementById('connectPort');
  const btnConnectModern = document.getElementById('btnConnectModern');
  const step4ConnectionStatus = document.getElementById('step4ConnectionStatus');
  const btnStep4Mirror = document.getElementById('btnStep4Mirror');
  const legacyIp = document.getElementById('legacyIp');
  const legacyPort = document.getElementById('legacyPort');
  const btnConnectLegacy = document.getElementById('btnConnectLegacy');
  const btnEnableTcpip = document.getElementById('btnEnableTcpip');

  // DOM Elements - Devices & Control
  const adbDevicesList = document.getElementById('adbDevicesList');
  const devicesCount = document.getElementById('devicesCount');
  const mirrorControlPanel = document.getElementById('mirrorControlPanel');
  const selectedDeviceName = document.getElementById('selectedDeviceName');
  const recordingIndicator = document.getElementById('recordingIndicator');
  const btnStartMirroring = document.getElementById('btnStartMirroring');
  const btnStopMirroring = document.getElementById('btnStopMirroring');
  const btnStopRecording = document.getElementById('btnStopRecording');
  const previewImage = document.getElementById('previewImage');
  const btnPreview = document.getElementById('btnPreview');
  const recentDevicesList = document.getElementById('recentDevicesList');

  // DOM Elements - Settings
  const btnToggleSettings = document.getElementById('btnToggleSettings');
  const settingsContent = document.getElementById('settingsContent');
  const qualityPreset = document.getElementById('qualityPreset');
  const maxSize = document.getElementById('maxSize');
  const bitRate = document.getElementById('bitRate');
  const maxFps = document.getElementById('maxFps');
  const selectTcpIp = document.getElementById('selectTcpIp');
  const stayAwake = document.getElementById('stayAwake');
  const turnScreenOff = document.getElementById('turnScreenOff');
  const alwaysOnTop = document.getElementById('alwaysOnTop');
  const noAudio = document.getElementById('noAudio');
  const showTouches = document.getElementById('showTouches');
  const recordScreen = document.getElementById('recordScreen');

  // DOM Elements - Actions & Logs
  const btnKillServer = document.getElementById('btnKillServer');
  const btnTurnOff = document.getElementById('btnTurnOff');
  const turnOffPanel = document.getElementById('flectTurnOffPanel');
  const turnOffStatus = document.getElementById('flectTurnOffStatus');
  const btnRefreshStatus = document.getElementById('btnRefreshStatus');
  const btnClearLogs = document.getElementById('btnClearLogs');
  const terminalLogs = document.getElementById('terminalLogs');

  // Global State variables
  let appState = {
    scrcpyInstalled: false,
    mirroringActive: false,
    mirroredDeviceId: null,
    recordingActive: false,
    autoDiscovery: { lastScanAt: null, devices: [], needsPairingCount: 0, scanning: false, lastError: null, lastHint: '' },
    adbRunning: false,
    devices: [],
    selectedDeviceId: null
  };
  let liveUpdateInProgress = false;
  let liveUpdatePending = false;
  let pendingLiveReason = '';
  let liveApplyTimer = null;
  let previewedDeviceId = null;
  let previewAutoAttemptedId = null;
  let previewObjectUrl = null;
  let qrPairingSessionId = null;
  let step4DeviceId = null;
  let mirrorStartPending = false;
  let qrPairingPollTimer = null;
  let stream = null;
  let turningOff = false;

  // 0. TOAST NOTIFICATION SYSTEM
  const toastContainer = document.getElementById('toastContainer');
  const toastIcons = { success: '✓', error: '✕', warning: '!', info: 'i' };
  const toastTitles = { success: 'Success', error: 'Error', warning: 'Heads up', info: 'Info' };

  function showToast(message, type = 'info', options = {}) {
    if (!toastContainer) return null;
    const { title, duration = 4500 } = options;

    const toast = document.createElement('div');
    toast.className = `toast toast-${type}`;
    toast.innerHTML = `
      <div class="toast-icon">${toastIcons[ type ] || 'i'}</div>
      <div class="toast-content">
        <div class="toast-title"></div>
        <div class="toast-message"></div>
      </div>
      <button class="toast-close" aria-label="Dismiss">&times;</button>
      <div class="toast-progress"></div>
    `;
    toast.querySelector('.toast-title').textContent = title || toastTitles[ type ] || 'Notice';
    toast.querySelector('.toast-message').textContent = message;
    const progress = toast.querySelector('.toast-progress');

    let hideTimer = null;
    const dismiss = () => {
      if (toast.classList.contains('hide')) return;
      clearTimeout(hideTimer);
      toast.classList.add('hide');
      toast.classList.remove('show');
      setTimeout(() => toast.remove(), 400);
    };

    toast.querySelector('.toast-close').addEventListener('click', dismiss);
    toastContainer.appendChild(toast);
    requestAnimationFrame(() => toast.classList.add('show'));

    if (duration > 0) {
      progress.style.animation = `toast-countdown ${duration}ms linear forwards`;
      hideTimer = setTimeout(dismiss, duration);
      toast.addEventListener('mouseenter', () => {
        clearTimeout(hideTimer);
        progress.style.animationPlayState = 'paused';
      });
      toast.addEventListener('mouseleave', () => {
        progress.style.animationPlayState = 'running';
        hideTimer = setTimeout(dismiss, 1800);
      });
    } else {
      progress.style.display = 'none';
    }
    return toast;
  }

  // 1. TABS SYSTEM
  tabButtons.forEach(btn => {
    btn.addEventListener('click', () => {
      tabButtons.forEach(b => b.classList.remove('active'));
      tabPanes.forEach(p => p.classList.remove('active'));
      btn.classList.add('active');
      const targetPane = document.getElementById(`pane-${btn.dataset.tab}`);
      if (targetPane) targetPane.classList.add('active');
    });
  });

  // 2. SCRCPY SETTINGS PANEL COLLAPSE
  btnToggleSettings.addEventListener('click', () => {
    btnToggleSettings.classList.toggle('collapsed');
    settingsContent.classList.toggle('collapsed');
  });

  // 3. SETTINGS PRESETS LOGIC
  const presets = {
    // Match preset labels shown in the UI.
    high: { maxSize: '1920', bitRate: '8', fps: '60' },
    ultra: { maxSize: '1920', bitRate: '16', fps: '60' },
    low: { maxSize: '768', bitRate: '4', fps: '30' }
  };

  function applyPreset() {
    const selected = qualityPreset.value;
    const customGroups = document.querySelectorAll('.custom-option-group');

    if (selected === 'custom') {
      customGroups.forEach(g => g.classList.remove('disabled'));
    } else {
      customGroups.forEach(g => g.classList.add('disabled'));
      const values = presets[ selected ];
      if (values) {
        maxSize.value = values.maxSize;
        bitRate.value = values.bitRate;
        maxFps.value = values.fps;
      }
    }
  }

  qualityPreset.addEventListener('change', applyPreset);
  applyPreset(); // run on load

  // 4. FETCH STATUS & REFRESH UI
  async function refreshStatus() {
    if (turningOff) return;
    try {
      const res = await fetch('/api/status');
      if (!res.ok || turningOff) return;
      const status = await res.json();
      if (turningOff) return;
      if (btnTurnOff && status.canTurnOff) btnTurnOff.hidden = false;

      appState.scrcpyInstalled = status.scrcpyInstalled;
      appState.mirroringActive = status.mirroringActive;
      appState.mirroredDeviceId = status.mirroredDeviceId || null;
      appState.recordingActive = !!status.recordingActive;
      appState.autoDiscovery = status.autoDiscovery || { lastScanAt: null, devices: [], needsPairingCount: 0, scanning: false, lastError: null, lastHint: '' };
      appState.adbRunning = status.adbRunning;
      appState.devices = status.devices;

      // Update Scrcpy Install State UI. When binaries are installed the
      // downloader must always stay hidden, regardless of any leftover/stuck
      // download state, so it can never reappear once scrcpy is present.
      if (status.scrcpyInstalled) {
        setIndicatorState(statusScrcpy, 'active', 'Installed');
        downloaderSection.classList.add('hidden');
        downloadProgressBar.classList.add('hidden');
        connectionWizardCard.classList.remove('hidden');
      } else {
        setIndicatorState(statusScrcpy, 'inactive', 'Missing');
        connectionWizardCard.classList.add('hidden');
        downloaderSection.classList.remove('hidden');
        if (status.downloadState.active) {
          btnDownloadScrcpy.classList.add('hidden');
          downloadProgressBar.classList.remove('hidden');
          updateDownloadProgressUI(status.downloadState);
        } else {
          btnDownloadScrcpy.classList.remove('hidden');
          downloadProgressBar.classList.add('hidden');
        }
      }

      // Update ADB State UI
      if (status.adbRunning) {
        setIndicatorState(statusAdb, 'active', 'Running');
      } else {
        setIndicatorState(statusAdb, 'inactive', 'Stopped');
      }

      // Update Mirroring State UI
      if (status.mirroringActive) {
        setIndicatorState(statusMirroring, 'active', 'Active');
        btnStartMirroring.disabled = true;
        btnStopMirroring.classList.remove('hidden');
        mirrorControlPanel.classList.add('mirroring-active');
        if (status.recordingActive) {
          btnStopRecording.classList.remove('hidden');
        } else {
          btnStopRecording.classList.add('hidden');
        }
      } else {
        setIndicatorState(statusMirroring, 'inactive', 'Inactive');
        btnStartMirroring.disabled = mirrorStartPending || liveUpdateInProgress;
        btnStopMirroring.classList.add('hidden');
        btnStopRecording.classList.add('hidden');
        mirrorControlPanel.classList.remove('mirroring-active');
      }

      // Render Devices list
      renderDevicesList(status.devices);
      renderDiscoveryList();

    } catch (e) {
      addTerminalLog(`Error fetching system status: ${e.message}`, 'error');
    }
  }

  function setIndicatorState(element, state, valueText) {
    element.className = 'indicator';
    if (state === 'active') element.classList.add('status-active');
    if (state === 'inactive') element.classList.add('status-inactive');
    if (state === 'pending') element.classList.add('status-pending');
    element.querySelector('.value').innerText = valueText;
  }

  function escapeHtml(value) {
    const entities = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
    return String(value ?? '').replace(/[&<>"']/g, ch => entities[ch]);
  }

  function renderDevicesList(devices) {
    updateStep4Mirroring();
    devicesCount.innerText = `${devices.length} Active`;

    if (devices.length === 0) {
      adbDevicesList.innerHTML = `<p class="empty-state">No devices currently connected to ADB.</p>`;
      mirrorControlPanel.classList.add('hidden');
      appState.selectedDeviceId = null;
      return;
    }

    // Auto-select first device if currently selected device is not connected or none is selected
    const stillConnected = devices.some(d => d.id === appState.selectedDeviceId);
    if (!stillConnected || !appState.selectedDeviceId) {
      appState.selectedDeviceId = devices[ 0 ].id;
    }

    let listHtml = '';
    devices.forEach(device => {
      const isSelected = appState.selectedDeviceId === device.id;
      const isMirroring = appState.mirroringActive && appState.mirroredDeviceId === device.id;
      const isRecording = isMirroring && appState.recordingActive;
      const displayName = device.name || device.id;

      const selectClass = isSelected ? 'selected' : '';
      const connectionType = device.id.includes('.') ? '📶 Wireless' : '🔌 USB';
      const mirroringBadge = isMirroring ? '<span class="badge">🎬 Mirroring</span>' : '';
      const recordingBadge = isRecording ? '<span class="badge">🔴 Recording</span>' : '';
      const statusDetails = device.name ? `${device.status.toUpperCase()} • ${device.id}` : device.status.toUpperCase();

      listHtml += `
        <div class="adb-device-item ${selectClass}" data-id="${escapeHtml(device.id)}">
          <div class="device-left">
            <span class="device-icon">${device.id.includes('.') ? '📱' : '🔌'}</span>
            <div class="device-meta">
              <span class="device-id">${escapeHtml(displayName)}</span>
              <span class="device-status">${escapeHtml(statusDetails)}</span>
            </div>
          </div>
          <div class="device-right">
            ${mirroringBadge}
            ${recordingBadge}
            <span class="badge">${connectionType}</span>
          </div>
        </div>
      `;
    });

    adbDevicesList.innerHTML = listHtml;

    // Add Click listeners to device items
    document.querySelectorAll('.adb-device-item').forEach(item => {
      item.addEventListener('click', () => {
        document.querySelectorAll('.adb-device-item').forEach(i => i.classList.remove('selected'));
        item.classList.add('selected');
        appState.selectedDeviceId = item.dataset.id;
        updateMirrorControlBar();
      });
    });

    updateMirrorControlBar();
  }

  function getDeviceDisplayNameById(deviceId) {
    const match = appState.devices.find(d => d.id === deviceId);
    return match?.name || deviceId || 'Unknown Device';
  }

  function renderDiscoveryList() {
    const discovery = appState.autoDiscovery || { devices: [], needsPairingCount: 0, scanning: false, lastScanAt: null, lastError: null, lastHint: '' };
    const items = discovery.devices || [];
    const lastScanText = discovery.lastScanAt
      ? `Last scan: ${new Date(discovery.lastScanAt).toLocaleTimeString()}`
      : 'Waiting for first scan...';
    btnDiscoveryScan.disabled = !!discovery.scanning;
    btnDiscoveryScan.innerText = discovery.scanning ? 'Scanning...' : 'Scan';

    if (discovery.scanning) {
      connectionWizardCard.classList.add('scanning');
    } else {
      connectionWizardCard.classList.remove('scanning');
    }

    if (!items.length) {
      const hint = discovery.lastError
        ? `Discovery issue: ${discovery.lastError}`
        : (discovery.lastHint || '');
      discoverySummary.innerText = discovery.scanning
        ? `Scanning network... ${lastScanText}`
        : `No wireless debugging devices discovered yet. ${lastScanText}${hint ? ` • ${hint}` : ''}`;
      discoveryList.innerHTML = `<p class="empty-state">Open Wireless Debugging on your phone to be discovered.</p>`;
      return;
    }

    const readyCount = items.filter(i => i.status === 'paired_connected').length;
    const needsPairingCount = items.filter(i => i.status === 'needs_pairing').length;
    const waitingEndpointCount = items.filter(i => i.status === 'waiting_pairing_endpoint').length;
    discoverySummary.innerText = `${readyCount} ready • ${needsPairingCount} need pairing • ${waitingEndpointCount} waiting endpoint • ${lastScanText}`;

    let html = '';
    items.forEach(item => {
      const endpoint = item.connectEndpoint || item.pairingEndpoint || item.host;
      const statusText = item.status === 'paired_connected'
        ? 'Ready (already paired)'
        : item.status === 'discovered_not_connected'
          ? 'Found (select to connect)'
          : item.status === 'waiting_pairing_endpoint'
            ? 'Waiting for pairing endpoint'
            : 'Pairing required';
      const badge = item.status === 'paired_connected'
        ? '✅ Ready'
        : item.status === 'discovered_not_connected'
          ? '🔗 Connect'
          : item.status === 'waiting_pairing_endpoint'
            ? '⏳ Waiting'
            : '🔐 Pair';

      html += `
        <div class="recent-device-item discovery-item"
             data-status="${escapeHtml(item.status)}"
             data-name="${escapeHtml(item.name)}"
             data-connect-endpoint="${escapeHtml(item.connectEndpoint)}"
             data-pairing-endpoint="${escapeHtml(item.pairingEndpoint)}"
             data-host="${escapeHtml(item.host)}">
          <div class="recent-device-info">
            <span class="recent-device-ip">${escapeHtml(item.name)}</span>
            <span class="recent-device-date">${statusText} • ${escapeHtml(endpoint)}</span>
            <span class="recent-device-date">${escapeHtml(item.detail)}</span>
          </div>
          <div class="recent-device-actions">
            <span class="badge">${badge}</span>
          </div>
        </div>
      `;
    });

    discoveryList.innerHTML = html;
    discoveryList.querySelectorAll('.discovery-item').forEach(itemEl => {
      itemEl.addEventListener('click', async () => {
        const status = itemEl.dataset.status || '';
        const name = itemEl.dataset.name || 'device';
        const connectEndpoint = itemEl.dataset.connectEndpoint || '';
        const pairingEndpoint = itemEl.dataset.pairingEndpoint || '';

        // Open Android 11+ tab since pairing/connect flow is there.
        const modernTabBtn = document.querySelector('.tab-btn[data-tab="modern"]');
        if (modernTabBtn) modernTabBtn.click();

        if (pairingEndpoint) {
          const [ pairHost, pairPortValue ] = pairingEndpoint.split(':');
          pairIp.value = pairHost || pairIp.value;
          pairPort.value = pairPortValue || pairPort.value;
        } else if (itemEl.dataset.host) {
          pairIp.value = itemEl.dataset.host;
        }

        if (!connectEndpoint) {
          if (status === 'waiting_pairing_endpoint') {
            addTerminalLog(
              `Selected ${name}. Waiting for pairing endpoint. On some phones scan may not expose it; if that happens, manually enter pairing IP/port from the phone and continue.`,
              'system'
            );
            return;
          }
          addTerminalLog(`Selected ${name}. Pairing is required first. Open "Pair device with pairing code" on your phone. If scan does not update, use the phone's pairing IP/port manually.`, 'system');
          return;
        }

        const [ connectHost, connectPortValue ] = connectEndpoint.split(':');
        connectIp.value = connectHost || connectIp.value;
        connectPort.value = connectPortValue || connectPort.value;

        if (status === 'paired_connected') {
          const connectedDevice = appState.devices.find(d => d.id === connectEndpoint);
          if (connectedDevice) {
            appState.selectedDeviceId = connectedDevice.id;
            renderDevicesList(appState.devices);
            addTerminalLog(`Selected ${name}. Ready to mirror.`, 'success');
            return;
          }
        }

        addTerminalLog(`Connecting to discovered device ${name} (${connectEndpoint})...`, 'system');
        await connectDevice(connectHost, connectPortValue);
      });
    });

    const firstNeedsPairing = items.find(i => i.status === 'needs_pairing' && i.pairingEndpoint);
    // Never replace a manually entered endpoint or an in-progress pairing.
    if (firstNeedsPairing && !pairIp.value && !pairPort.value && !pairCode.value && !btnPair.disabled) {
      const [ host, port ] = firstNeedsPairing.pairingEndpoint.split(':');
      pairIp.value = host || pairIp.value;
      pairPort.value = port || pairPort.value;
    }
  }

  function updateMirrorControlBar() {
    if (appState.selectedDeviceId) {
      mirrorControlPanel.classList.remove('hidden');

      // The selected device is only "the one being mirrored" when its id matches
      // the active mirrored device reported by the server.
      const selectedIsMirrored = appState.mirroringActive
        && !!appState.mirroredDeviceId
        && appState.mirroredDeviceId === appState.selectedDeviceId;

      if (selectedIsMirrored) {
        const mirroredName = getDeviceDisplayNameById(appState.mirroredDeviceId);
        selectedDeviceName.innerText = `${mirroredName} (currently mirroring)`;
      } else {
        selectedDeviceName.innerText = getDeviceDisplayNameById(appState.selectedDeviceId);
      }

      // Only show the recording badge for the device that is actually being
      // recorded — never on a different/idle device.
      recordingIndicator.classList.toggle('hidden', !(selectedIsMirrored && appState.recordingActive));

      // Keep the screen preview in sync with the selected device. Clear a stale
      // preview from a different device, and auto-capture once per new device.
      if (previewedDeviceId && previewedDeviceId !== appState.selectedDeviceId) {
        clearPreview();
      }
      if (previewAutoAttemptedId !== appState.selectedDeviceId) {
        previewAutoAttemptedId = appState.selectedDeviceId;
        capturePreview(appState.selectedDeviceId);
      }
    } else {
      mirrorControlPanel.classList.add('hidden');
      recordingIndicator.classList.add('hidden');
      previewAutoAttemptedId = null;
      clearPreview();
    }
  }

  function clearPreview() {
    if (previewObjectUrl) {
      URL.revokeObjectURL(previewObjectUrl);
      previewObjectUrl = null;
    }
    previewedDeviceId = null;
    previewImage.classList.add('hidden');
    previewImage.removeAttribute('src');
  }

  async function capturePreview(deviceId) {
    const serial = deviceId || appState.selectedDeviceId;
    if (!serial) return;

    btnPreview.classList.add('loading');
    try {
      const res = await fetch(`/api/preview?serial=${encodeURIComponent(serial)}`);
      if (!res.ok) {
        let msg = `Preview failed (HTTP ${res.status}).`;
        try { const j = await res.json(); if (j.error) msg = j.error; } catch (_) { /* non-JSON */ }
        throw new Error(msg);
      }
      const blob = await res.blob();

      // Ignore the result if the user switched devices while we were fetching.
      if (serial !== appState.selectedDeviceId) return;

      if (previewObjectUrl) URL.revokeObjectURL(previewObjectUrl);
      previewObjectUrl = URL.createObjectURL(blob);
      previewImage.src = previewObjectUrl;
      previewImage.classList.remove('hidden');
      previewedDeviceId = serial;
    } catch (e) {
      addTerminalLog(`Screen preview failed: ${e.message}`, 'error');
    } finally {
      btnPreview.classList.remove('loading');
    }
  }

  // 5. EVENT STREAM (SSE) CONNECTION
  function connectEventStream() {
    if (turningOff) return;
    const eventSource = new EventSource('/api/events');
    stream = eventSource;

    eventSource.addEventListener('log-history', (e) => {
      const data = JSON.parse(e.data);
      terminalLogs.innerHTML = '';
      data.logs.forEach(log => {
        appendLogLine(log);
      });
      scrollToBottom();
    });

    eventSource.addEventListener('log', (e) => {
      const data = JSON.parse(e.data);
      appendLogLine(data.message);
      scrollToBottom();
    });

    eventSource.addEventListener('download-progress', (e) => {
      const data = JSON.parse(e.data);
      updateDownloadProgressUI(data);
    });

    eventSource.addEventListener('status-change', (e) => {
      refreshStatus();
    });

    eventSource.addEventListener('installed', (e) => {
      addTerminalLog('Scrcpy installed successfully!', 'success');
      showToast('Scrcpy binaries installed. You are ready to mirror.', 'success', { title: 'Install Complete' });
      btnDownloadScrcpy.classList.remove('hidden');
      downloadProgressBar.classList.add('hidden');
      refreshStatus();
    });

    eventSource.addEventListener('mirroring-started', (e) => {
      const data = JSON.parse(e.data || '{}');
      appState.mirroringActive = true;
      appState.mirroredDeviceId = data.deviceId || appState.selectedDeviceId;
      appState.recordingActive = !!data.recordingEnabled;
      addTerminalLog('Mirroring session launched.', 'scrcpy');
      refreshStatus();
    });

    eventSource.addEventListener('mirroring-ended', (e) => {
      const data = JSON.parse(e.data);
      appState.mirroringActive = false;
      appState.mirroredDeviceId = null;
      appState.recordingActive = false;
      addTerminalLog(`Mirroring session ended. Exit code: ${data.code}`, 'scrcpy');
      refreshStatus();
    });

    eventSource.onerror = (err) => {
      console.error('SSE Error:', err);
      eventSource.close();
      // Reconnect after 3 seconds
      if (!turningOff) setTimeout(connectEventStream, 3000);
    };
  }

  function appendLogLine(lineText) {
    const line = document.createElement('div');
    line.className = 'log-line';

    // Classify line source for color coding
    if (lineText.includes('adb pair') || lineText.includes('[ADB Pair]')) {
      line.classList.add('adb-line');
    } else if (lineText.includes('[ADB') || lineText.includes('ADB Error') || lineText.includes('Running: adb')) {
      line.classList.add('adb-line');
    } else if (lineText.includes('scrcpy:') || lineText.includes('[Scrcpy]')) {
      line.classList.add('scrcpy-line');
    } else if (lineText.includes('[System]') || lineText.includes('[Server]') || lineText.includes('[Download]')) {
      line.classList.add('system-line');
    } else if (lineText.toLowerCase().includes('error') || lineText.toLowerCase().includes('failed')) {
      line.classList.add('error-line');
    }

    line.innerText = lineText;
    terminalLogs.appendChild(line);
  }

  function addTerminalLog(text, type = 'system') {
    const timestamp = new Date().toLocaleTimeString();
    const line = `[${timestamp}] [Client] ${text}`;
    appendLogLine(line);
    scrollToBottom();
  }

  function collectMirroringSettings(useMirroredDevice = false) {
    const targetSerial = useMirroredDevice
      ? (appState.mirroredDeviceId || appState.selectedDeviceId)
      : appState.selectedDeviceId;

    return {
      serial: targetSerial,
      selectTcpIp: selectTcpIp.checked,
      maxSize: maxSize.value !== '0' ? maxSize.value : null,
      bitRate: bitRate.value,
      fps: maxFps.value !== '0' ? maxFps.value : null,
      stayAwake: stayAwake.checked,
      turnScreenOff: turnScreenOff.checked,
      alwaysOnTop: alwaysOnTop.checked,
      noAudio: noAudio.checked,
      showTouches: showTouches.checked,
      record: recordScreen.checked
    };
  }

  async function restartMirroringLive(reason) {
    if (!appState.mirroringActive) return;

    if (liveUpdateInProgress) {
      liveUpdatePending = true;
      pendingLiveReason = reason || 'settings change';
      return;
    }

    liveUpdateInProgress = true;
    btnStopMirroring.disabled = true;
    btnStartMirroring.disabled = true;
    addTerminalLog(`Applying live settings (${reason || 'update'})...`, 'system');

    try {
      const stopRes = await fetch('/api/stop-scrcpy', { method: 'POST' });
      const stopData = await stopRes.json();
      if (!stopRes.ok || !stopData.success) {
        throw new Error(stopData.error || stopData.message || 'Failed to stop current mirroring session.');
      }

      // Surface recording finalization feedback (e.g. "Recording saved and finalized: ...").
      if (stopData.message && /recording/i.test(stopData.message)) {
        const incomplete = /incomplete/i.test(stopData.message);
        showToast(stopData.message, incomplete ? 'warning' : 'success', { title: incomplete ? 'Recording Warning' : 'Recording Saved', duration: 7000 });
      }

      const settings = collectMirroringSettings(true);
      const startRes = await fetch('/api/start-scrcpy', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(settings)
      });
      const startData = await startRes.json();
      if (!startRes.ok || !startData.success) {
        throw new Error(startData.error || startData.message || 'Failed to restart mirroring with new settings.');
      }

      addTerminalLog(`Live settings applied (${reason || 'update'}).`, 'success');
    } catch (e) {
      addTerminalLog(`Live apply failed: ${e.message}`, 'error');
    } finally {
      liveUpdateInProgress = false;
      btnStopMirroring.disabled = false;
      if (!appState.mirroringActive) {
        btnStartMirroring.disabled = false;
      }

      if (liveUpdatePending) {
        const nextReason = pendingLiveReason || 'queued update';
        liveUpdatePending = false;
        pendingLiveReason = '';
        setTimeout(() => restartMirroringLive(nextReason), 100);
      }
    }
  }

  function scheduleLiveApply(reason) {
    if (!appState.mirroringActive) return;
    if (liveApplyTimer) clearTimeout(liveApplyTimer);
    liveApplyTimer = setTimeout(() => {
      restartMirroringLive(reason);
    }, 250);
  }

  function scrollToBottom() {
    terminalLogs.scrollTop = terminalLogs.scrollHeight;
  }

  function updateDownloadProgressUI(data) {
    downloadProgressFill.style.width = `${data.progress}%`;
    downloadProgressText.innerText = `Downloading: ${data.progress}%`;

    const downloadedMB = (data.downloaded / 1024 / 1024).toFixed(1);
    const totalMB = (data.total / 1024 / 1024).toFixed(1);
    downloadProgressBytes.innerText = `${downloadedMB} MB / ${totalMB} MB`;
  }

  // 6. ACTION HANDLERS: DOWNLOAD & CORE ACTIONS
  btnDownloadScrcpy.addEventListener('click', async () => {
    try {
      btnDownloadScrcpy.classList.add('hidden');
      downloadProgressBar.classList.remove('hidden');
      addTerminalLog('Initiating Scrcpy download...', 'system');

      const res = await fetch('/api/download', { method: 'POST' });
      const data = await res.json();
      if (data.error) {
        addTerminalLog(`Download failed: ${data.error}`, 'error');
        showToast(data.error, 'error', { title: 'Download Failed' });
        btnDownloadScrcpy.classList.remove('hidden');
        downloadProgressBar.classList.add('hidden');
      }
    } catch (e) {
      addTerminalLog(`Error starting download: ${e.message}`, 'error');
      showToast(e.message, 'error', { title: 'Download Error' });
      btnDownloadScrcpy.classList.remove('hidden');
      downloadProgressBar.classList.add('hidden');
    }
  });

  btnKillServer.addEventListener('click', async () => {
    try {
      addTerminalLog('Killing ADB server...', 'adb');
      const res = await fetch('/api/kill-server', { method: 'POST' });
      const data = await res.json();
      if (data.success) {
        addTerminalLog('ADB server reset successfully.', 'success');
        showToast('ADB daemon restarted.', 'success', { title: 'ADB Restarted' });
      } else {
        addTerminalLog(`Failed to restart ADB: ${data.error}`, 'error');
        showToast(data.error || 'Could not restart the ADB daemon.', 'error', { title: 'ADB Restart Failed' });
      }
      setTimeout(refreshStatus, 1000);
    } catch (e) {
      addTerminalLog(`Error restarting ADB: ${e.message}`, 'error');
      showToast(e.message, 'error', { title: 'ADB Error' });
    }
  });

  btnTurnOff?.addEventListener('click', async () => {
    if (turningOff) return;
    if (appState.mirroringActive && !window.confirm(
      appState.recordingActive
        ? 'Stop mirroring, save the current recording, and turn off Flect?'
        : 'Stop mirroring and turn off Flect?'
    )) return;
    turningOff = true;
    btnTurnOff.disabled = true;
    turnOffPanel.hidden = false;
    turnOffStatus.textContent = 'Turning off Flect…';
    try {
      const response = await fetch('/api/shutdown', {
        method: 'POST',
        cache: 'no-store',
        headers: { 'X-Flect-Shutdown': 'turn-off' }
      });
      const result = await response.json();
      if (!response.ok || result.success !== true) {
        throw new Error(result.error || 'Flect could not turn off.');
      }
      stream?.close();
      clearInterval(refreshTimer);
      clearTimeout(liveApplyTimer);
      clearTimeout(qrPairingPollTimer);
      document.querySelector('.dashboard-grid').hidden = true;
      document.querySelector('.dashboard-grid').inert = true;
      document.querySelector('.top-actions').inert = true;
      document.getElementById('flectUpdatePanel').hidden = true;
      turnOffStatus.textContent = 'Flect is off. You can close this tab. Relaunch Flect to use it again.';
      turnOffStatus.focus();
    } catch (error) {
      turningOff = false;
      btnTurnOff.disabled = false;
      turnOffStatus.textContent = error instanceof TypeError
        ? 'Flect did not confirm shutdown. Check its launcher window.'
        : error.message;
      if (!stream || stream.readyState === EventSource.CLOSED) connectEventStream();
    }
  });

  btnRefreshStatus.addEventListener('click', refreshStatus);
  btnPreview.addEventListener('click', () => capturePreview());
  btnDiscoveryScan.addEventListener('click', async () => {
    try {
      btnDiscoveryScan.disabled = true;
      btnDiscoveryScan.innerText = 'Scanning...';
      const res = await fetch('/api/discovery/scan', { method: 'POST' });
      const data = await res.json();
      if (data?.autoDiscovery) {
        appState.autoDiscovery = data.autoDiscovery;
      }
      await refreshStatus();
    } catch (e) {
      addTerminalLog(`Discovery scan failed: ${e.message}`, 'error');
      showToast(e.message, 'error', { title: 'Scan Failed' });
    } finally {
      btnDiscoveryScan.disabled = false;
      btnDiscoveryScan.innerText = 'Scan';
    }
  });

  btnClearLogs.addEventListener('click', () => {
    terminalLogs.innerHTML = `<div class="log-line system-line">[System] Console cleared.</div>`;
  });

  // 7. PAIRING & CONNECTING API HANDLERS
  function stopQrPairingPoll() {
    clearTimeout(qrPairingPollTimer);
    qrPairingPollTimer = null;
  }

  function updateStep4Mirroring() {
    const device = step4DeviceId && appState.devices.find(item => item.id === step4DeviceId && item.status === 'device');
    btnStep4Mirror.classList.toggle('hidden', !device);
    btnStep4Mirror.disabled = !device || turningOff || mirrorStartPending || liveUpdateInProgress || appState.mirroringActive;
    if (step4DeviceId) {
      step4ConnectionStatus.textContent = device
        ? appState.mirroringActive
          ? 'Mirroring is running. Stop it before starting another session.'
          : `${device.name || 'Phone'} connected. You can start mirroring here or adjust the settings first.`
        : 'This phone is no longer ready. Reconnect it to start mirroring.';
    }
  }

  function selectStep4Device(deviceId) {
    step4DeviceId = deviceId;
    if (!appState.mirroringActive && appState.devices.some(item => item.id === deviceId && item.status === 'device')) {
      appState.selectedDeviceId = deviceId;
      renderDevicesList(appState.devices);
    } else {
      updateStep4Mirroring();
    }
  }

  function goToStep4() {
    const modernTab = document.querySelector('.tab-btn[data-tab="modern"]');
    if (modernTab && !modernTab.classList.contains('active')) modernTab.click();
    const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    step4Connect.scrollIntoView({ block: 'center', behavior: reduceMotion ? 'instant' : 'smooth' });
    (connectIp.value ? connectPort : connectIp).focus({ preventScroll: true });
  }

  btnQrContinue.addEventListener('click', goToStep4);

  function offerStep4Port(pairedIp) {
    step4DeviceId = null;
    updateStep4Mirroring();
    // Never carry over a saved endpoint or use Android’s QR pairing port.
    connectIp.value = pairedIp || '';
    connectPort.value = '';
    step4ConnectionStatus.textContent = pairedIp
      ? 'IP filled in. Enter just the port shown on your phone.'
      : 'Enter the IP and port shown on your phone.';
    goToStep4();
  }

  function renderQrPairingSession(session) {
    // Both launchers finish QR pairing before the user connects in Step 4.
    const paired = ['paired', 'paired_not_connected'].includes(session.status);
    const connected = session.status === 'connected'; // Older native launcher.
    const message = paired
      ? 'Phone paired. Use the port under IP address & Port on the main Wireless debugging screen.'
      : session.message;
    qrPairingStatus.innerText = message;
    qrPairingPanel.classList.toggle('is-success', paired || connected);
    qrPairingPanel.classList.toggle('is-error', ['failed', 'expired'].includes(session.status));
    btnQrContinue.classList.toggle('hidden', !paired);

    qrPairingImage.parentElement.classList.toggle('hidden', paired || connected || session.status === 'connecting');
    if (paired || connected || ['failed', 'expired', 'cancelled'].includes(session.status)) {
      stopQrPairingPoll();
      btnQrPair.disabled = false;
      btnQrPair.innerText = 'Generate New Pairing QR Code';
      btnQrCancel.classList.add('hidden');
    }
    if (paired) {
      showToast(message, 'success', { title: 'Phone Paired', duration: 6500 });
      offerStep4Port(session.pairedIp);
    } else if (connected) {
      showToast(message, 'success', { title: 'Phone Connected', duration: 6500 });
      refreshStatus().then(() => {
        if (!turningOff && qrPairingSessionId === session.id && session.deviceId) {
          selectStep4Device(session.deviceId);
        }
      });
    } else if (['failed', 'expired'].includes(session.status)) {
      showToast(session.message, 'error', { title: 'QR Pairing Failed', duration: 7000 });
    }
  }

  async function pollQrPairingStatus() {
    const id = qrPairingSessionId;
    if (!id || turningOff) return;
    try {
      const res = await fetch(`/api/pair/qr/status?id=${encodeURIComponent(id)}`);
      const data = await res.json();
      if (qrPairingSessionId !== id || turningOff) return;
      if (!res.ok || !data.success) throw new Error(data.error || 'Could not read QR pairing status.');
      if (data.session.id !== qrPairingSessionId) return;
      renderQrPairingSession(data.session);
      if (['waiting', 'pairing', 'connecting'].includes(data.session.status)) {
        qrPairingPollTimer = setTimeout(pollQrPairingStatus, 1200);
      }
    } catch (error) {
      if (qrPairingSessionId !== id || turningOff) return;
      stopQrPairingPoll();
      btnQrPair.disabled = false;
      btnQrPair.innerText = 'Generate New Pairing QR Code';
      qrPairingStatus.innerText = error.message;
      qrPairingPanel.classList.add('is-error');
      showToast(error.message, 'error', { title: 'QR Pairing Error' });
    }
  }

  btnQrPair.addEventListener('click', async () => {
    if (btnQrPair.disabled) return;
    stopQrPairingPoll();
    btnQrPair.disabled = true;
    btnQrPair.innerText = 'Generating...';
    qrPairingPanel.classList.remove('is-success', 'is-error');
    btnQrContinue.classList.add('hidden');
    try {
      const res = await fetch('/api/pair/qr/start', { method: 'POST' });
      const data = await res.json();
      if (!res.ok || !data.success) throw new Error(data.error || 'Could not start QR pairing.');

      qrPairingSessionId = data.session.id;
      step4DeviceId = null;
      step4ConnectionStatus.textContent = '';
      updateStep4Mirroring();
      qrPairingImage.src = data.session.qrDataUrl;
      qrPairingPanel.classList.remove('hidden');
      btnQrCancel.classList.remove('hidden');
      btnQrPair.innerText = 'QR Pairing Active';
      renderQrPairingSession(data.session);
      addTerminalLog('QR pairing started. Scan the code from the phone\'s Wireless debugging screen.', 'system');
      qrPairingPollTimer = setTimeout(pollQrPairingStatus, 600);
    } catch (error) {
      btnQrPair.disabled = false;
      btnQrPair.innerText = 'Generate Pairing QR Code';
      showToast(error.message, 'error', { title: 'QR Pairing Error' });
    }
  });

  btnQrCancel.addEventListener('click', async () => {
    stopQrPairingPoll();
    const id = qrPairingSessionId;
    qrPairingSessionId = null;
    await fetch('/api/pair/qr/cancel', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id })
    }).catch(() => {});
    qrPairingPanel.classList.add('hidden');
    btnQrPair.disabled = false;
    btnQrPair.innerText = 'Generate Pairing QR Code';
  });

  btnPair.addEventListener('click', async () => {
    if (btnPair.disabled) return;
    const ip = pairIp.value.trim();
    const port = pairPort.value.trim();
    const code = pairCode.value.trim();

    if (!ip || !port || !code) {
      showToast('Please fill out the IP, Port, and Pairing Code.', 'warning');
      return;
    }

    const controller = new AbortController();
    // Allow the server's 30-second ADB timeout to report first, but also recover
    // if the local server or the HTTP connection stops responding.
    const requestTimeout = setTimeout(() => controller.abort(), 35000);
    try {
      btnPair.disabled = true;
      btnPair.innerText = 'Pairing...';
      addTerminalLog(`Initiating pairing to ${ip}:${port}...`, 'system');

      const res = await fetch('/api/pair', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ ip, port, code }),
        signal: controller.signal
      });
      const data = await res.json();

      if (data.success) {
        const message = 'Phone paired. If it does not appear under Connected Devices, use the port on the main Wireless debugging screen.';
        addTerminalLog(message, 'success');
        showToast(message, 'success', { title: 'Phone Paired', duration: 6500 });
        // The pairing port is not the connection port.
        if (!connectIp.value) connectIp.value = ip;
        pairCode.value = '';
        refreshStatus();
      } else {
        addTerminalLog(`Pairing failed: ${data.error}`, 'error');
        showToast(data.error || 'Pairing failed. Check the IP, Port, and Pairing Code.', 'error', { title: 'Pairing Failed' });
      }
    } catch (e) {
      const message = e.name === 'AbortError'
        ? 'Flect did not respond within 35 seconds. Check that Flect is still running, then retry with a fresh pairing code. Check the phone for a completed pairing before retrying.'
        : e.message;
      addTerminalLog(`Pairing Error: ${message}`, 'error');
      showToast(message, 'error', { title: 'Pairing Error' });
    } finally {
      clearTimeout(requestTimeout);
      btnPair.disabled = false;
      btnPair.innerText = 'Pair Device';
    }
  });

  async function connectDevice(ip, port, fromStep4 = false) {
    if (!ip || !port) {
      showToast('Please specify the Connection IP and Port.', 'warning');
      return;
    }

    try {
      addTerminalLog(`Connecting to device ${ip}:${port}...`, 'system');

      const res = await fetch('/api/connect', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ ip, port })
      });
      const data = await res.json();

      if (data.success) {
        // Use the launcher’s canonical endpoint and confirm the specific phone is
        // online. A reply from the connect command alone isn't enough to mirror.
        const connectedId = data.deviceId || `${ip.includes(':') ? `[${ip}]` : ip}:${Number(port)}`;
        await refreshStatus();
        let connectedDevice = appState.devices.find(d => d.id === connectedId && d.status === 'device');
        if (fromStep4 && !connectedDevice) {
          await new Promise(resolve => setTimeout(resolve, 750));
          await refreshStatus();
          connectedDevice = appState.devices.find(d => d.id === connectedId && d.status === 'device');
        }
        if (fromStep4 && (!connectedDevice || turningOff)) {
          if (!turningOff) step4ConnectionStatus.textContent = 'The phone is not ready yet. Unlock it, accept any prompt, then try connecting again.';
          return;
        }
        if (fromStep4) selectStep4Device(connectedId);
        addTerminalLog(`Connected to ${connectedId}.`, 'success');
        saveRecentDevice(ip, port, connectedDevice?.name || null);
        showToast(`Connected to ${connectedDevice?.name || connectedId}.`, 'success', { title: 'Device Connected' });
      } else {
        addTerminalLog(`Connection failed: ${data.error}`, 'error');
        if (fromStep4) step4ConnectionStatus.textContent = 'Could not connect. Check the port on the main Wireless debugging screen and try again.';
        showToast(data.error || 'Could not connect to the device.', 'error', { title: 'Connection Failed' });
      }
    } catch (e) {
      addTerminalLog(`Connect Error: ${e.message}`, 'error');
      if (fromStep4) step4ConnectionStatus.textContent = 'Could not reach the connection service. Check that Flect is still running and try again.';
      showToast(e.message, 'error', { title: 'Connection Error' });
    }
  }

  btnConnectModern.addEventListener('click', async () => {
    if (btnConnectModern.disabled || turningOff) return;
    const ip = connectIp.value.trim();
    const port = connectPort.value.trim();
    if (!ip || !/^\d{1,5}$/.test(port) || Number(port) < 1 || Number(port) > 65535) {
      step4ConnectionStatus.textContent = ip
        ? 'Enter a valid connection port (1–65535) from the main Wireless debugging screen.'
        : 'Enter the phone’s IP and port from the main Wireless debugging screen.';
      (ip ? connectPort : connectIp).focus();
      return;
    }
    btnConnectModern.disabled = true;
    step4DeviceId = null;
    updateStep4Mirroring();
    step4ConnectionStatus.textContent = 'Connecting to your phone…';
    try {
      await connectDevice(ip, port, true);
    } finally {
      btnConnectModern.disabled = false;
    }
  });

  connectPort.addEventListener('keydown', event => {
    if (event.key === 'Enter' && !event.isComposing) btnConnectModern.click();
  });

  btnConnectLegacy.addEventListener('click', () => {
    connectDevice(legacyIp.value.trim(), legacyPort.value.trim());
  });

  btnEnableTcpip.addEventListener('click', async () => {
    try {
      btnEnableTcpip.disabled = true;
      btnEnableTcpip.innerText = 'Enabling...';
      addTerminalLog('Sending TCP/IP activation command (requires USB connection)...', 'system');

      const res = await fetch('/api/tcpip', { method: 'POST' });
      const data = await res.json();

      if (data.success) {
        addTerminalLog(`Wireless TCP/IP mode enabled: ${data.message}`, 'success');
        showToast('TCP/IP enabled on port 5555. Unplug USB, enter the phone IP, and connect wirelessly.', 'success', { title: 'Wireless Mode Enabled', duration: 6500 });
      } else {
        addTerminalLog(`Failed to enable TCP/IP: ${data.error}`, 'error');
        showToast('Make sure your phone is connected via USB with USB Debugging enabled.', 'error', { title: 'TCP/IP Failed' });
      }
    } catch (e) {
      addTerminalLog(`TCP/IP activation error: ${e.message}`, 'error');
      showToast(e.message, 'error', { title: 'TCP/IP Error' });
    } finally {
      btnEnableTcpip.disabled = false;
      btnEnableTcpip.innerText = 'Enable TCP/IP Mode over USB';
    }
  });

  // 8. MIRRORING CONTROLS HANDLERS
  async function startMirroring(deviceId) {
    if (turningOff || mirrorStartPending || liveUpdateInProgress || appState.mirroringActive) return;
    if (!appState.devices.some(device => device.id === deviceId && device.status === 'device')) {
      showToast('Connect a phone before you start mirroring.', 'warning');
      return;
    }
    mirrorStartPending = true;
    btnStartMirroring.disabled = true;
    appState.selectedDeviceId = deviceId;
    renderDevicesList(appState.devices);
    const settings = collectMirroringSettings(false);

    try {
      addTerminalLog(`Starting screen mirroring on ${deviceId}...`, 'system');

      const res = await fetch('/api/start-scrcpy', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(settings)
      });
      const data = await res.json();
      if (!data.success) {
        addTerminalLog(`Start mirroring failed: ${data.error}`, 'error');
        showToast(data.error || 'Could not start mirroring.', 'error', { title: 'Mirroring Failed' });
      } else {
        showToast(`Mirroring ${getDeviceDisplayNameById(deviceId)}${settings.record ? ' (recording)' : ''}.`, 'success', { title: 'Mirroring Started' });
        await refreshStatus();
      }
    } catch (e) {
      addTerminalLog(`Start Mirroring Error: ${e.message}`, 'error');
      showToast(e.message, 'error', { title: 'Mirroring Error' });
    } finally {
      mirrorStartPending = false;
      btnStartMirroring.disabled = appState.mirroringActive;
      updateStep4Mirroring();
    }
  }

  btnStartMirroring.addEventListener('click', () => startMirroring(appState.selectedDeviceId));
  btnStep4Mirror.addEventListener('click', () => startMirroring(step4DeviceId));

  btnStopMirroring.addEventListener('click', async () => {
    try {
      addTerminalLog('Requesting screen mirroring stop...', 'system');
      btnStopMirroring.disabled = true;
      const res = await fetch('/api/stop-scrcpy', { method: 'POST' });
      const data = await res.json();
      addTerminalLog(data.message || 'Stop request completed.', data.success ? 'success' : 'error');
      showToast(data.message || 'Mirroring stopped.', data.success ? 'success' : 'error', { title: data.success ? 'Mirroring Stopped' : 'Stop Failed' });
    } catch (e) {
      addTerminalLog(`Stop Mirroring Error: ${e.message}`, 'error');
      showToast(e.message, 'error', { title: 'Stop Failed' });
    } finally {
      btnStopMirroring.disabled = false;
    }
  });

  btnStopRecording.addEventListener('click', async () => {
    if (!appState.mirroringActive || !appState.recordingActive) return;
    btnStopRecording.disabled = true;
    recordScreen.checked = false;
    addTerminalLog('Stopping recording and applying settings live...', 'system');
    await restartMirroringLive('recording stopped');
    btnStopRecording.disabled = false;
  });

  // Live apply: Turn Phone Screen Off toggle while mirroring is active.
  turnScreenOff.addEventListener('change', async () => {
    if (!appState.mirroringActive) return;

    const desiredOff = turnScreenOff.checked;
    turnScreenOff.disabled = true;
    addTerminalLog(
      desiredOff ? 'Applying live setting: turning phone screen off...' : 'Applying live setting: waking phone screen...',
      'system'
    );

    try {
      const res = await fetch('/api/live/turn-screen', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled: desiredOff })
      });
      const data = await res.json();

      if (!res.ok || !data.success) {
        throw new Error(data.error || data.message || 'Failed to apply live screen setting.');
      }

      addTerminalLog(data.message, 'success');
    } catch (e) {
      // Revert UI state if live apply fails.
      turnScreenOff.checked = !desiredOff;
      addTerminalLog(`Live screen setting failed: ${e.message}`, 'error');
    } finally {
      turnScreenOff.disabled = false;
    }
  });

  // Live apply for all other controls by restarting active mirroring with updated args.
  qualityPreset.addEventListener('change', () => scheduleLiveApply('quality preset changed'));
  maxSize.addEventListener('change', () => scheduleLiveApply('max resolution changed'));
  bitRate.addEventListener('change', () => scheduleLiveApply('bitrate changed'));
  maxFps.addEventListener('change', () => scheduleLiveApply('fps limit changed'));
  selectTcpIp.addEventListener('change', () => scheduleLiveApply('wireless mode preference changed'));
  stayAwake.addEventListener('change', () => scheduleLiveApply('stay awake changed'));
  alwaysOnTop.addEventListener('change', () => scheduleLiveApply('always on top changed'));
  noAudio.addEventListener('change', () => scheduleLiveApply('audio forwarding changed'));
  showTouches.addEventListener('change', () => scheduleLiveApply('touch indicators changed'));
  recordScreen.addEventListener('change', () => scheduleLiveApply('recording changed'));

  // 9. LOCAL STORAGE - RECENT DEVICES PROFILE MANAGEMENT
  function getRecentDevices() {
    const list = localStorage.getItem('recentDevices');
    return list ? JSON.parse(list) : [];
  }

  function saveRecentDevice(ip, port, name = null) {
    let list = getRecentDevices();

    // Remove if already exists to place it at top (most recent)
    list = list.filter(item => !(item.ip === ip && item.port === port));

    list.unshift({
      ip,
      port,
      name: name || null,
      date: new Date().toLocaleDateString()
    });

    // Cap list at 5 items
    if (list.length > 5) list.pop();

    localStorage.setItem('recentDevices', JSON.stringify(list));
    renderRecentDevices();
  }

  function deleteRecentDevice(ip, port) {
    let list = getRecentDevices();
    list = list.filter(item => !(item.ip === ip && item.port === port));
    localStorage.setItem('recentDevices', JSON.stringify(list));
    renderRecentDevices();
  }

  function renderRecentDevices() {
    const devices = getRecentDevices();
    if (devices.length === 0) {
      recentDevicesList.innerHTML = `<p class="empty-state">No recent connections. Pair/connect a device to save it.</p>`;
      return;
    }

    let html = '';
    devices.forEach(dev => {
      const endpoint = `${dev.ip}:${dev.port}`;
      const title = dev.name || endpoint;
      html += `
        <div class="recent-device-item">
          <div class="recent-device-info">
            <span class="recent-device-ip">${escapeHtml(title)}</span>
            <span class="recent-device-date">Last connected: ${escapeHtml(dev.date)} • ${escapeHtml(endpoint)}</span>
          </div>
          <div class="recent-device-actions">
            <button class="btn btn-outline btn-sm btn-quick-connect" data-ip="${escapeHtml(dev.ip)}" data-port="${escapeHtml(dev.port)}">Connect</button>
            <button class="btn-icon btn-delete-recent" data-ip="${escapeHtml(dev.ip)}" data-port="${escapeHtml(dev.port)}" title="Remove Profile">
              <svg viewBox="0 0 24 24" width="14" height="14" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"></polyline><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path></svg>
            </button>
          </div>
        </div>
      `;
    });

    recentDevicesList.innerHTML = html;

    // Quick Connect Click handler
    document.querySelectorAll('.btn-quick-connect').forEach(btn => {
      btn.addEventListener('click', () => {
        const ip = btn.dataset.ip;
        const port = btn.dataset.port;

        // Auto fill form based on active tab or default to connectIp
        const activeTab = document.querySelector('.tab-btn.active').dataset.tab;
        if (activeTab === 'modern') {
          connectIp.value = ip;
          connectPort.value = port;
        } else {
          legacyIp.value = ip;
        }

        connectDevice(ip, port);
      });
    });

    // Delete Profile handler
    document.querySelectorAll('.btn-delete-recent').forEach(btn => {
      btn.addEventListener('click', () => {
        const ip = btn.dataset.ip;
        const port = btn.dataset.port;
        deleteRecentDevice(ip, port);
      });
    });
  }

  // Initial Launch Routines
  refreshStatus();
  renderRecentDevices();
  connectEventStream();

  // Periodically reconcile UI with real backend state. This catches cases where
  // a scrcpy session ends without an explicit event (window closed, crash) so a
  // phantom "mirroring"/"recording" indicator cannot linger on the dashboard.
  const refreshTimer = setInterval(refreshStatus, 5000);
});

document.addEventListener('DOMContentLoaded', () => {
  const button = document.getElementById('flectCheckUpdate');
  const install = document.getElementById('flectInstallUpdate');
  const details = document.getElementById('flectUpdateDetails');
  const panel = document.getElementById('flectUpdatePanel');
  const status = document.getElementById('flectUpdateStatus');
  const link = document.getElementById('flectReleaseLink');
  if (!button || !install || !details || !panel || !status || !link) return;

  const releases = 'https://github.com/LAP-Tutorials/flect/releases';
  let operation = 'idle';

  function showRelease(value) {
    link.href = releases;
    try {
      const url = new URL(value);
      if (url.origin === 'https://github.com' && !url.username && !url.password &&
          /^\/LAP-Tutorials\/flect\/releases\/tag\/[^/]+$/.test(url.pathname)) {
        link.href = url.origin + url.pathname;
      }
    } catch { /* Keep the official releases index if the tag URL is unavailable. */ }
    link.hidden = false;
  }

  button.addEventListener('click', async () => {
    if (operation !== 'idle') return;
    operation = 'checking';
    button.disabled = true;
    button.setAttribute('aria-expanded', 'true');
    panel.hidden = false;
    status.textContent = 'Checking for updates…';
    link.hidden = true;
    details.hidden = true;
    install.hidden = true;

    try {
      const response = await fetch('/api/update/check', { cache: 'no-store' });
      const result = await response.json();
      if (!response.ok) throw new Error('Update check unavailable');
      if (result.status === 'available') {
        status.textContent = 'Version ' + result.latestVersion + ' is available. You’re running ' + result.currentVersion + '.';
        showRelease(result.releaseUrl);
        if (result.installAvailable === true && ['portable', 'installer'].includes(result.packageKind)) {
          details.textContent = 'Stop mirroring before updating. Flect will close and reopen.' +
            (result.packageKind === 'portable' ? ' The new portable version goes next to this one. Your old files stay in place.' : '');
          details.hidden = false;
          install.hidden = false;
        }
      } else if (result.status === 'current') {
        status.textContent = 'You’re up to date with the latest stable release. Installed: ' + result.currentVersion + '.';
      } else {
        throw new Error('Unexpected update response');
      }
    } catch {
      status.textContent = 'Couldn’t check for updates. Try again or check GitHub Releases.';
      showRelease();
    } finally {
      operation = 'idle';
      button.disabled = false;
    }
  });

  install.addEventListener('click', async () => {
    if (operation !== 'idle' || install.hidden) return;
    operation = 'installing';
    button.disabled = true;
    install.disabled = true;
    status.textContent = 'Downloading and verifying the update. This can take up to 90 seconds…';
    try {
      const response = await fetch('/api/update/install', { method: 'POST', cache: 'no-store', headers: { 'X-Flect-Update': 'install' } });
      if (response.status !== 202) {
        const result = await response.json().catch(() => ({}));
        throw new Error(typeof result.error === 'string' && result.error.trim() ? result.error : 'Try again or open GitHub Releases.');
      }
      operation = 'applying';
      status.textContent = 'Update verified. Applying it now; Flect will close and reopen.';
      details.hidden = true;
      install.hidden = true;
    } catch (error) {
      status.textContent = 'Couldn’t install the update. ' + (error instanceof TypeError ? 'Check whether Flect is still running, then try again.' : error.message);
      operation = 'idle';
      button.disabled = false;
      install.disabled = false;
    }
  });
});
