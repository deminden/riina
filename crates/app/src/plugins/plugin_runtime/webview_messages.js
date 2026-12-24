// Wraps the message calls that `iina.overlay` and `iina.sidebar` share. The
// calls named in `documentCalls` open a new document, which drops the
// listeners of the previous one.
(webview, documentCalls) => {
    const { postMessage, onMessage } = webview;
    const listeners = new Map();
    for (const name of documentCalls) {
        const open = webview[name];
        webview[name] = (...args) => {
            const result = open(...args);
            listeners.clear();
            return result;
        };
    }
    webview.postMessage = (name, data) => postMessage(name, JSON.stringify(data));
    webview.onMessage = (name, callback) => {
        if (typeof callback !== 'function') throw new TypeError('callback must be a function');
        onMessage(name);
        const callbacks = listeners.get(name) || [];
        callbacks.push(callback);
        listeners.set(name, callbacks);
    };
    webview.__deliverMessage = (name, data) => {
        for (const callback of listeners.get(name) || []) callback(data);
    };
}
