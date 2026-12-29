const BRIDGE = 'http://127.0.0.1:18472/capture';
const ERROR_PAGE = /<(?:title|h1)(?:\s+[^>]*)?>\s*(?:403 Forbidden|404 Not Found|502 Bad Gateway|503 Service Unavailable)\s*<\/(?:title|h1)>/i;
const MAX_HOSTS = 500;
const MAX_EVENTS = 100;
let capture = null;
let lastCapture = null;
let pendingCommand = null;

function hostOf(url) {
  try {
    const parsed = new URL(url);
    if (!/^https?:$/.test(parsed.protocol)) return '';
    const host = parsed.hostname.toLowerCase().replace(/\.$/, '');
    if (host.startsWith('[')) return host.slice(1, -1) === '::' ? '' : host.slice(1, -1);
    if (host.length > 253 || host === '0.0.0.0' || host === '255.255.255.255'
        || host.split('.').some(label => !/^(?!-)[a-z0-9_-]{1,63}(?<!-)$/.test(label))) return '';
    return host;
  } catch {
    return '';
  }
}

function addEvent(state, url, reason) {
  const host = hostOf(url);
  if (!host || !['html_error', 'http_error', 'network_error'].includes(reason)) return;
  const key = `${host}|${reason}`;
  if (state.seen.has(key)) return;
  if (state.events.length >= MAX_EVENTS) {
    state.eventOverflow++;
    markIssue(state, host, reason);
    return;
  }
  state.seen.add(key);
  state.events.push({host, reason});
  markIssue(state, host, reason);
}

function observeRequest(state, url, type) {
  const host = hostOf(url);
  if (!host) return;
  let item = state.hosts.get(host);
  if (!item) {
    if (state.hosts.size >= MAX_HOSTS) {
      state.hostOverflow++;
      return;
    }
    item = {host, requests: 0, types: new Set(), issues: new Set()};
    state.hosts.set(host, item);
  }
  item.requests++;
  if (type) item.types.add(type);
}

function markIssue(state, host, reason) {
  state.hosts.get(host)?.issues.add(reason);
}

function issuePriority(item) {
  return item.issues.some(issue => issue !== 'browser_blocked') ? 2
    : item.issues.length ? 1 : 0;
}

function snapshotOf(state) {
  const hosts = [...state.hosts.values()].map(item => ({
    host: item.host,
    requests: item.requests,
    types: [...item.types].slice(0, 5),
    issues: [...item.issues]
  }));
  hosts.sort((a, b) => issuePriority(b) - issuePriority(a)
    || b.requests - a.requests || a.host.localeCompare(b.host));
  const events = state.events.slice(0, MAX_EVENTS);
  const eventHosts = new Set(events.map(event => event.host));
  const observed = hosts.filter(item => item.host !== state.site
    && !eventHosts.has(item.host) && !item.issues.includes('browser_blocked'))
    .slice(0, MAX_EVENTS).map(item => item.host);
  return {
    site: state.site,
    hosts,
    hostOverflow: state.hostOverflow,
    events,
    observed,
    eventOverflow: state.eventOverflow,
    blocked: state.blocked,
    delivered: false,
    interrupted: false
  };
}

async function savedCapture() {
  if (lastCapture) return lastCapture;
  lastCapture = (await chrome.storage.session.get('lastCapture')).lastCapture || null;
  return lastCapture;
}

async function saveCapture(snapshot) {
  lastCapture = snapshot;
  await chrome.storage.session.set({lastCapture: snapshot});
}

async function captureStatus() {
  const snapshot = capture ? snapshotOf(capture) : await savedCapture();
  return {active: Boolean(capture), snapshot, pendingCommand};
}

async function enableSession(source) {
  await chrome.debugger.sendCommand(source, 'Network.enable');
  await chrome.debugger.sendCommand(source, 'Target.setAutoAttach', {
    autoAttach: true,
    waitForDebuggerOnStart: false,
    flatten: true,
    filter: [{type: 'iframe', exclude: false}]
  });
}

async function startCapture() {
  if (capture) return;
  const [tab] = await chrome.tabs.query({active: true, currentWindow: true});
  const site = hostOf(tab?.url);
  if (!tab?.id || !site) return 'invalidTab';
  const state = {
    tabId: tab.id,
    site,
    requests: new Map(),
    events: [],
    seen: new Set(),
    hosts: new Map(),
    hostOverflow: 0,
    eventOverflow: 0,
    blocked: 0,
    pending: new Set(),
    timer: null
  };
  try {
    await chrome.debugger.attach({tabId: tab.id}, '1.3');
    capture = state;
    lastCapture = null;
    await chrome.storage.session.remove('lastCapture');
    await enableSession({tabId: tab.id});
    await chrome.action.setBadgeText({tabId: tab.id, text: 'REC'});
    await chrome.action.setBadgeBackgroundColor({tabId: tab.id, color: '#b73535'});
    state.timer = setTimeout(() => { runCommand('stop').catch(() => {}); }, 180000);
    await chrome.tabs.reload(tab.id, {bypassCache: true});
  } catch {
    clearTimeout(state.timer);
    capture = null;
    try { await chrome.debugger.detach({tabId: tab.id}); } catch {}
    try { await chrome.action.setBadgeText({tabId: tab.id, text: ''}); } catch {}
    return 'attachFailed';
  }
}

async function stopCapture() {
  const state = capture;
  if (!state) return 'notActive';
  clearTimeout(state.timer);
  await Promise.allSettled([...state.pending]);
  capture = null;
  try { await chrome.debugger.detach({tabId: state.tabId}); } catch {}
  try { await chrome.action.setBadgeText({tabId: state.tabId, text: ''}); } catch {}
  const snapshot = snapshotOf(state);
  await saveCapture(snapshot);
  return sendCapture();
}

async function sendCapture() {
  const snapshot = await savedCapture();
  if (!snapshot) return 'noCapture';
  const payload = JSON.stringify({site: snapshot.site, events: snapshot.events,
    observed: snapshot.observed || [], blocked: snapshot.blocked});
  try {
    const response = await fetch(BRIDGE, {
      method: 'POST',
      redirect: 'error',
      credentials: 'omit',
      signal: AbortSignal.timeout(5000),
      headers: {'Content-Type': 'text/plain', 'X-Throne-Capture': '1'},
      body: payload
    });
    snapshot.delivered = response.status === 204;
  } catch {
    snapshot.delivered = false;
  }
  await saveCapture(snapshot);
  if (!snapshot.delivered) return 'deliveryFailed';
}

// A reopened popup can poll while the previous popup or the timeout is sending.
async function runCommand(command) {
  const operation = command === 'start' ? startCapture
    : command === 'stop' ? stopCapture
    : command === 'send' ? sendCapture : null;
  if (command === 'status' || pendingCommand) return captureStatus();
  if (!operation) return {...await captureStatus(), errorCode: 'unknownCommand'};
  pendingCommand = command;
  let errorCode;
  try {
    errorCode = await operation();
  } finally {
    pendingCommand = null;
  }
  return {...await captureStatus(), errorCode};
}

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  runCommand(message.command).then(sendResponse, () => sendResponse({
    active: Boolean(capture), errorCode: 'workerError'
  }));
  return true;
});

chrome.debugger.onEvent.addListener((source, method, params) => {
  const state = capture;
  if (!state || source.tabId !== state.tabId) return;
  if (method === 'Target.attachedToTarget') {
    enableSession({tabId: state.tabId, sessionId: params.sessionId}).catch(() => {});
    return;
  }
  const key = `${source.sessionId || 'root'}:${params.requestId}`;
  if (method === 'Network.requestWillBeSent') {
    const url = params.request?.url || '';
    const type = params.type || '';
    observeRequest(state, url, type);
    state.requests.set(key, {url, type});
  } else if (method === 'Network.responseReceived') {
    const previous = state.requests.get(key) || {};
    const response = params.response || {};
    const item = {
      url: response.url || previous.url,
      type: params.type || previous.type,
      status: response.status || 0,
      mimeType: response.mimeType || '',
      contentLength: Number(response.headers?.['content-length'] || response.headers?.['Content-Length'] || 0)
    };
    if (!previous.url) observeRequest(state, item.url, item.type);
    else if (item.type) state.hosts.get(hostOf(item.url))?.types.add(item.type);
    state.requests.set(key, item);
    if (item.status >= 400) addEvent(state, item.url, 'http_error');
  } else if (method === 'Network.loadingFailed') {
    const item = state.requests.get(key);
    if (params.errorText?.includes('ERR_BLOCKED_BY_CLIENT')) {
      state.blocked++;
      if (item) markIssue(state, hostOf(item.url), 'browser_blocked');
    }
    else if (item) addEvent(state, item.url, 'network_error');
    state.requests.delete(key);
  } else if (method === 'Network.loadingFinished') {
    const item = state.requests.get(key);
    state.requests.delete(key);
    if (!item || item.type !== 'Document' || !item.mimeType.startsWith('text/html') ||
        item.status >= 400 || item.contentLength > 16384 || params.encodedDataLength > 16384) return;
    const pending = chrome.debugger.sendCommand(source, 'Network.getResponseBody', {requestId: params.requestId})
      .then(response => {
        let body = response?.body || '';
        if (response?.base64Encoded) body = atob(body);
        if (body.length <= 8192 && ERROR_PAGE.test(body)) addEvent(state, item.url, 'html_error');
      })
      .catch(() => {});
    state.pending.add(pending);
    pending.finally(() => state.pending.delete(pending));
  }
});

chrome.debugger.onDetach.addListener(source => {
  if (capture?.tabId === source.tabId) {
    const state = capture;
    clearTimeout(state.timer);
    capture = null;
    const snapshot = snapshotOf(state);
    snapshot.interrupted = true;
    saveCapture(snapshot).catch(() => {});
    chrome.action.setBadgeText({tabId: source.tabId, text: ''}).catch(() => {});
  }
});
