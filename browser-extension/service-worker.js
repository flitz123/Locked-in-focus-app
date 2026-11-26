const STATE_URL = 'http://127.0.0.1:43871/api/v1/site-blocks';
const RULE_ID_LIMIT = 1000;
const REFRESH_INTERVAL_MS = 1000;

let active = false;
let blockedWebsites = [];
let currentSignature = '';
let lastBridgeWarning = 0;

function parseWebsite(value) {
    try {
        const url = new URL(value);
        if (url.protocol !== 'http:' && url.protocol !== 'https:') return null;
        return {
            hostname: url.hostname.toLowerCase(),
            pathname: url.pathname === '/' ? '' : url.pathname
        };
    } catch {
        return null;
    }
}

function matchesWebsite(value, website) {
    let url;
    try {
        url = new URL(value);
    } catch {
        return false;
    }
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return false;

    const host = url.hostname.toLowerCase();
    const hostMatches = host === website.hostname || host.endsWith(`.${website.hostname}`);
    return hostMatches && (!website.pathname || url.pathname.startsWith(website.pathname));
}

function buildRules(sites) {
    return sites.slice(0, RULE_ID_LIMIT).flatMap((site, index) => {
        const parsed = parseWebsite(site);
        if (!parsed) return [];
        return [{
            id: index + 1,
            priority: 1,
            action: { type: 'block' },
            condition: {
                urlFilter: `||${parsed.hostname}^${parsed.pathname}`,
                resourceTypes: ['main_frame']
            }
        }];
    });
}

async function closeOpenBlockedTabs() {
    const sites = blockedWebsites
        .map(parseWebsite)
        .filter(Boolean);
    if (!active || sites.length === 0) return;

    const tabs = await chrome.tabs.query({});
    const tabIds = tabs
        .filter(tab => tab.id !== undefined && tab.url && sites.some(site => matchesWebsite(tab.url, site)))
        .map(tab => tab.id);
    if (tabIds.length > 0) {
        await chrome.tabs.remove(tabIds);
    }
}

async function refreshState() {
    let nextActive = false;
    let nextSites = [];
    try {
        const response = await fetch(STATE_URL, { cache: 'no-store' });
        if (!response.ok) throw new Error(`Local app returned HTTP ${response.status}`);
        const state = await response.json();
        nextActive = state.active === true;
        nextSites = Array.isArray(state.blockedWebsites) ? state.blockedWebsites : [];
        lastBridgeWarning = 0;
    } catch (error) {
        const now = Date.now();
        if (now - lastBridgeWarning > 15000) {
            console.warn('Locked-In Focus website bridge is unavailable:', error);
            lastBridgeWarning = now;
        }
    }

    const signature = JSON.stringify([nextActive, nextSites]);
    active = nextActive;
    blockedWebsites = nextActive ? nextSites : [];
    if (signature === currentSignature) return;

    const existingRules = await chrome.declarativeNetRequest.getDynamicRules();
    await chrome.declarativeNetRequest.updateDynamicRules({
        removeRuleIds: existingRules.map(rule => rule.id),
        addRules: active ? buildRules(blockedWebsites) : []
    });
    currentSignature = signature;
    await closeOpenBlockedTabs();
}

async function closeTabIfBlocked(tabId, value) {
    if (tabId === undefined || !active || !value) return;
    const sites = blockedWebsites.map(parseWebsite).filter(Boolean);
    if (sites.some(site => matchesWebsite(value, site))) {
        try {
            await chrome.tabs.remove(tabId);
        } catch (error) {
            console.debug('Blocked tab was already closed:', error);
        }
    }
}

chrome.webNavigation.onBeforeNavigate.addListener(details => {
    if (details.frameId === 0) {
        void closeTabIfBlocked(details.tabId, details.url);
    }
});

chrome.webNavigation.onHistoryStateUpdated.addListener(details => {
    if (details.frameId === 0) {
        void closeTabIfBlocked(details.tabId, details.url);
    }
});

chrome.tabs.onUpdated.addListener((tabId, changeInfo, tab) => {
    if (changeInfo.url || changeInfo.status === 'complete') {
        void closeTabIfBlocked(tabId, changeInfo.url || tab.url);
    }
});

void refreshState();
setInterval(() => void refreshState(), REFRESH_INTERVAL_MS);
