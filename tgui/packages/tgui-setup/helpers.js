/* eslint-disable */

(function () {
  // Utility functions
  const hasOwn = Object.prototype.hasOwnProperty;
  const assign = function (target) {
    for (let i = 1; i < arguments.length; i++) {
      const source = arguments[i];
      for (const key in source) {
        if (hasOwn.call(source, key)) {
          target[key] = source[key];
        }
      }
    }
    return target;
  };
  const parseMetaTag = function (name) {
    const content = document.getElementById(name).getAttribute('content');
    if (content === `[${name}]`) {
      return null;
    }
    return content;
  };

  // BYOND API object
  // ------------------------------------------------------

  const Byond = (window.Byond = {});

  // Expose inlined metadata
  Byond.windowId = parseMetaTag('tgui:windowId');
  Byond.storageCdn = parseMetaTag('tgui:storagecdn');

  // Backwards compatibility
  window.__windowId__ = Byond.windowId;

  // Page lifecycle breadcrumbs. The bundle reports them (tgui/errors.ts) once it can; a failure
  // report carries the latest, so a page that never got that far still says where it stopped.
  const MAX_CRUMBS = 60;
  Byond.crumbs = [];
  Byond.crumb = function (stage, detail) {
    Byond.crumbs.push({
      stage: stage,
      at: Math.round(window.performance ? performance.now() : 0),
      detail: detail,
      sent: false,
    });
    if (Byond.crumbs.length > MAX_CRUMBS) {
      Byond.crumbs.shift();
    }
  };
  Byond.crumb('script-start', 'readyState=' + document.readyState);
  // Whether the parser has finished the page (Byond.documentParsed); see paceNavigation and the asset loaders.
  let pageParsed = document.readyState !== 'loading';
  document.addEventListener('DOMContentLoaded', function () {
    Byond.crumb('dom-content-loaded');
  });

  // Early lifecycle report, from the page's own setup script: the bundle's reporter (tgui/errors.ts) can only speak once the bundle has
  // run, so a bundle that never ran left no trace at all. These go to the server's tgui log as plain `log` messages (ns "lifecycle"):
  // script start, DOMContentLoaded, and, if the bundle has not started by then, a line saying so with the page's trail.
  const crumbText = function () {
    return Byond.crumbs
      .slice(-12)
      .map(function (c) {
        return c.stage + '@' + c.at + (c.detail ? '(' + c.detail + ')' : '');
      })
      .join(' ');
  };
  const reportEarly = function (what) {
    try {
      Byond.sendMessage({
        type: 'log',
        ns: 'lifecycle',
        message: what + ' | ' + crumbText(),
      });
    } catch (e) {
      // The reporter must never be what breaks the page.
    }
  };
  Byond.reportEarly = reportEarly;
  const bundleStarted = function () {
    return Byond.crumbs.some(function (c) {
      return c.stage === 'bundle-start';
    });
  };
  setTimeout(function () {
    reportEarly('script-start');
  }, 0);
  document.addEventListener('DOMContentLoaded', function () {
    reportEarly('dom-content-loaded');
  });
  [4000, 12000].forEach(function (wait) {
    setTimeout(function () {
      if (!bundleStarted()) {
        reportEarly('bundle-not-started after ' + wait + 'ms');
      }
    }, wait);
  });

  // Trident engine version
  Byond.TRIDENT = (function () {
    const groups = navigator.userAgent.match(/Trident\/(\d+).+?;/i);
    const majorVersion = groups && groups[1];
    return majorVersion ? parseInt(majorVersion, 10) : null;
  })();

  // Blink engine version
  Byond.BLINK = (function () {
    const groups = navigator.userAgent.match(/Chrome\/(\d+)\./);
    const majorVersion = groups && groups[1];
    return majorVersion ? parseInt(majorVersion, 10) : null;
  })();

  // Basic checks to detect whether this page runs in BYOND
  const isByond =
    (Byond.TRIDENT !== null || Byond.BLINK !== null || window.cef_to_byond) &&
    location.hostname === '127.0.0.1' &&
    location.search !== '?external';
  // As of BYOND 515 the path doesn't seem to include tmp dir anymore if you're trying to open tgui in external browser and looking why it doesn't work
  // && location.pathname.indexOf('/tmp') === 0

  // Version constants
  Byond.IS_BYOND = isByond;

  // Strict mode flag
  Byond.strictMode = Boolean(Number(parseMetaTag('tgui:strictMode')));

  // Callbacks for asynchronous calls
  Byond.__callbacks__ = [];

  // Reviver for BYOND JSON
  const byondJsonReviver = function (key, value) {
    if (typeof value === 'object' && value !== null && value.__number__) {
      return parseFloat(value.__number__);
    }
    return value;
  };

  // A `byond://` call is a navigation. Navigations started in the same task replace one another (only the last
  // one survives), so a page that sends several messages in one go (its startup reports, the replies to a burst of
  // server messages) lost all but one, or all of them when a winget/winset came last. Calls therefore leave one per
  // task: the first at once, the others MIN_CALL_GAP_MS after the one before, in the order they were made.
  const MIN_CALL_GAP_MS = 4;
  const pendingNavigations = [];
  let lastNavigationAt = -MIN_CALL_GAP_MS;
  let navigationTimer = null;
  const clockNow = function () {
    return window.performance ? performance.now() : Date.now();
  };
  // The one place the page navigates to BYOND (replaceable: a test records what would be sent).
  Byond.navigate = function (href) {
    location.href = href;
  };
  const drainNavigations = function () {
    navigationTimer = null;
    const wait = lastNavigationAt + MIN_CALL_GAP_MS - clockNow();
    if (wait > 0) {
      navigationTimer = setTimeout(drainNavigations, wait);
      return;
    }
    const href = pendingNavigations.shift();
    lastNavigationAt = clockNow();
    Byond.navigate(href);
    if (pendingNavigations.length) {
      navigationTimer = setTimeout(drainNavigations, MIN_CALL_GAP_MS);
    }
  };
  // A byond:// navigation made while the document is still being parsed stops the parser in the 516 WebView2: the
  // rest of the page (the document shim, #react-root, the body-end script) is never parsed, readyState goes on to
  // complete, and the bundle then starts on a page with no root (React error 299). The page's first call (the
  // script-start report) left from a timer while the parser was still on the body, so a page that parsed in more
  // than one task lost its body. Calls made before the document is parsed wait for documentParsed() below.
  let callsDeferred = false;
  const paceNavigation = function (href) {
    pendingNavigations.push(href);
    if (!pageParsed) {
      if (!callsDeferred) {
        callsDeferred = true;
        Byond.crumb('calls-deferred', 'readyState=' + document.readyState);
      }
      return;
    }
    if (navigationTimer === null) {
      drainNavigations();
    }
  };

  // Makes a BYOND call.
  // See: https://secure.byond.com/docs/ref/skinparams.html
  Byond.call = function (path, params) {
    // Not running in BYOND, abort.
    if (!isByond) {
      return;
    }
    // Build the URL
    let url = `${path || ''}?`;
    let i = 0;
    if (params) {
      for (const key in params) {
        if (hasOwn.call(params, key)) {
          if (i++ > 0) {
            url += '&';
          }
          let value = params[key];
          if (value === null || value === undefined) {
            value = '';
          }
          url += `${encodeURIComponent(key)}=${encodeURIComponent(value)}`;
        }
      }
    }

    // If we're a Chromium client, just use the fancy method
    if (window.cef_to_byond) {
      cef_to_byond(`byond://${url}`);
      return;
    }

    // Perform a standard call via location.href
    if (url.length < 2048) {
      paceNavigation(`byond://${url}`);
      return;
    }
    // Send an HTTP request to DreamSeeker's HTTP server.
    // Allows sending much bigger payloads.
    const xhr = new XMLHttpRequest();
    xhr.open('GET', url);
    xhr.send();
  };

  Byond.callAsync = function (path, params) {
    if (!window.Promise) {
      throw new Error('Async calls require API level of ES2015 or later.');
    }
    const index = Byond.__callbacks__.length;
    const promise = new window.Promise((resolve) => {
      Byond.__callbacks__.push(resolve);
    });
    Byond.call(
      path,
      assign({}, params, {
        callback: `Byond.__callbacks__[${index}]`,
      })
    );
    return promise;
  };

  Byond.topic = function (params) {
    return Byond.call('', params);
  };

  Byond.command = function (command) {
    return Byond.call('winset', {
      command: command,
    });
  };

  Byond.winget = function (id, propName) {
    if (id === null) {
      id = '';
    }
    const isArray = propName instanceof Array;
    const isSpecific = propName && propName !== '*' && !isArray;
    let promise = Byond.callAsync('winget', {
      id: id,
      property: (isArray && propName.join(',')) || propName || '*',
    });
    if (isSpecific) {
      promise = promise.then((props) => {
        return props[propName];
      });
    }
    return promise;
  };

  Byond.winset = function (id, propName, propValue) {
    if (id === null) {
      id = '';
    } else if (typeof id === 'object') {
      return Byond.call('winset', id);
    }
    const props = {};
    if (typeof propName === 'string') {
      props[propName] = propValue;
    } else {
      assign(props, propName);
    }
    props.id = id;
    return Byond.call('winset', props);
  };

  Byond.parseJson = function (json) {
    try {
      return JSON.parse(json, byondJsonReviver);
    } catch (err) {
      throw new Error(`JSON parsing error: ${err?.message}`);
    }
  };

  const MAX_PACKET_SIZE = 1024;

  Byond.sendMessage = function (type, payload) {
    let message =
      typeof type === 'string' ? { type: type, payload: payload } : type;
    // JSON-encode the payload

    if (message.payload !== null && message.payload !== undefined) {
      message.payload = JSON.stringify(message.payload);

      if (!Byond.TRIDENT && message.payload.length > MAX_PACKET_SIZE && type !== "payloadChunk") {
        const chunks = [];

        for (
          let i = 0, charsLength = message.payload.length;
          i < charsLength;
          i += MAX_PACKET_SIZE
        ) {
          chunks.push(message.payload.substring(i, i + MAX_PACKET_SIZE));
        }

        for (let i = 0; i < chunks.length; i++) {
          const to_send = chunks[i];

          message = {
            type: type,
            packet: to_send,
            packetId: i + 1,
            totalPackets: chunks.length,
            tgui: 1,
            window_id: Byond.windowId,
          };
          Byond.topic(message);
        }

        return;
      }
    }

    // Append an identifying header
    assign(message, {
      tgui: 1,
      window_id: Byond.windowId,
    });
    Byond.topic(message);
  };

  // This function exists purely for debugging, do not use it in code!
  Byond.injectMessage = function (type, payload) {
    window.update(JSON.stringify({ type: type, payload: payload }));
  };

  Byond.subscribe = function (listener) {
    window.update.flushQueue(listener);
    window.update.listeners.push(listener);
  };

  Byond.subscribeTo = function (type, listener) {
    const _listener = function (_type, payload) {
      if (_type === type) {
        listener(payload);
      }
    };
    window.update.flushQueue(_listener);
    window.update.listeners.push(_listener);
  };

  // Asset loaders
  // ------------------------------------------------------

  const RETRY_ATTEMPTS = 5;
  const RETRY_WAIT_INITIAL = 500;
  const RETRY_WAIT_INCREMENT = 500;

  const loadedAssetByUrl = {};

  const isStyleSheetLoaded = function (node, url) {
    const styleSheet = node.sheet;
    if (styleSheet) {
      return styleSheet.rules.length > 0;
    }
    return false;
  };

  const injectNode = function (node) {
    if (!document.body) {
      setTimeout(() => {
        injectNode(node);
      });
      return;
    }
    const refs = document.body.childNodes;
    const ref = refs[refs.length - 1];
    ref.parentNode.insertBefore(node, ref.nextSibling);
  };

  // The page start waits for the parsed document, by construction: sync bundles asked for while the document is
  // still parsing, and every call to BYOND made by then (see paceNavigation), are held here and let go once, in the
  // order asked for, when the parser is done. That point is the page's own body-end script (Byond.documentParsed,
  // tgui.html: by then #react-root and the document shim exist), or DOMContentLoaded / readystatechange for a page
  // without one, whichever comes first.
  const heldNodes = [];
  Byond.documentParsed = function (reason) {
    if (pageParsed) {
      return;
    }
    pageParsed = true;
    Byond.crumb(
      'document-parsed',
      reason + ' assets=' + heldNodes.length + ' calls=' + pendingNavigations.length
    );
    while (heldNodes.length) {
      injectNode(heldNodes.shift());
    }
    if (pendingNavigations.length && navigationTimer === null) {
      drainNavigations();
    }
  };
  if (!pageParsed) {
    document.addEventListener('DOMContentLoaded', function () {
      Byond.documentParsed('dom-content-loaded');
    });
    document.addEventListener('readystatechange', function () {
      if (document.readyState !== 'loading') {
        Byond.documentParsed('readystatechange');
      }
    });
  }

  const loadAsset = function (options) {
    const url = options.url;
    const type = options.type;
    const sync = options.sync;
    const attempt = options.attempt || 0;
    if (loadedAssetByUrl[url]) {
      return;
    }
    loadedAssetByUrl[url] = options;
    // Generic retry function
    const retry = function () {
      // The asset may still be on its way (browse_rsc at join), so loading never gives up;
      // one log line tells the server when it has not arrived after several attempts
      // (a webroot helper that is not running looks exactly like this from the page).
      if (attempt === RETRY_ATTEMPTS) {
        Byond.sendMessage({
          type: 'log',
          message: `tgui_error: asset '${url}' failed to load after ${attempt} attempts; still retrying.`,
        });
      }
      setTimeout(
        () => {
          loadedAssetByUrl[url] = null;
          options.attempt = attempt + 1;
          loadAsset(options);
        },
        RETRY_WAIT_INITIAL +
          Math.min(attempt, RETRY_ATTEMPTS) * RETRY_WAIT_INCREMENT
      );
    };
    // JS specific code
    if (type === 'js') {
      let node = document.createElement('script');
      node.type = 'text/javascript';
      node.crossOrigin = 'anonymous';
      node.src = url;
      // Dynamic scripts keep their insertion order only with async switched off.
      node.async = !sync;
      node.onerror = function () {
        node.onerror = null;
        node.parentNode.removeChild(node);
        node = null;
        retry();
      };
      // A script added from script is async whatever `defer` says: it runs the moment it
      // arrives, and from the cache that can be before the parser has reached the page's
      // root element, so the bundle found no #react-root and mounted nothing. A sync asset
      // waits for the parsed document, and the sync ones still run in the order they were
      // asked for.
      if (sync && !pageParsed) {
        Byond.crumb('asset-held', url.slice(-40));
        heldNodes.push(node);
        return;
      }
      injectNode(node);
      return;
    }
    // CSS specific code
    if (type === 'css') {
      let node = document.createElement('link');
      node.type = 'text/css';
      node.rel = 'stylesheet';
      node.crossOrigin = 'anonymous';
      node.href = url;
      // Temporarily set media to something inapplicable
      // to ensure it'll fetch without blocking render
      if (!sync) {
        node.media = 'only x';
      }
      const removeNodeAndRetry = function () {
        node.parentNode.removeChild(node);
        node = null;
        retry();
      };
      // 516: Chromium won't call onload() if there is a 404 error
      // Legacy IE doesn't use onerror, so we retain that
      // https://developer.mozilla.org/en-US/docs/Web/HTML/Element/link#stylesheet_load_events
      node.onerror = function () {
        node.onerror = null;
        removeNodeAndRetry();
      };
      node.onload = function () {
        node.onload = null;
        if (isStyleSheetLoaded(node, url)) {
          // Render the stylesheet
          node.media = 'all';
          return;
        }
        removeNodeAndRetry();
      };
      injectNode(node);
      return;
    }
  };

  Byond.loadJs = function (url, sync) {
    loadAsset({ url: url, sync: sync, type: 'js' });
  };

  Byond.loadCss = function (url, sync) {
    loadAsset({ url: url, sync: sync, type: 'css' });
  };

  Byond.saveBlob = function (blob, filename, ext) {
    if (window.navigator.msSaveBlob) {
      window.navigator.msSaveBlob(blob, filename);
    } else if (window.showSaveFilePicker) {
      const accept = {};
      accept[blob.type] = [ext];

      const opts = {
        suggestedName: filename,
        types: [
          {
            description: 'SS13 file',
            accept: accept,
          },
        ],
      };

      window
        .showSaveFilePicker(opts)
        .then(function (file) {
          return file.createWritable();
        })
        .then(function (file) {
          return file.write(blob).then(function () {
            return file.close();
          });
        })
        .catch(function () {});
    }
  };

  // Icon cache
  Byond.iconRefMap = {};
})();

// Error handling
// ------------------------------------------------------

window.onerror = function (msg, url, line, col, error) {
  window.onerror.errorCount = (window.onerror.errorCount || 0) + 1;
  // Proper stacktrace
  let stack = error && error.stack;
  // Ghetto stacktrace
  if (!stack) {
    stack = `${msg}\n   at ${url}:${line}${col ? `:${col}` : ''}`;
  }
  // Augment the stack
  stack = window.__augmentStack__(stack, error);
  // Print error to the page
  if (Byond.strictMode) {
    const errorRoot = document.getElementById('FatalError');
    const errorStack = document.getElementById('FatalError__stack');
    if (errorRoot) {
      errorRoot.className = 'FatalError FatalError--visible';
      if (window.onerror.__stack__) {
        window.onerror.__stack__ += '\n\n' + stack;
      } else {
        window.onerror.__stack__ = stack;
      }
      const textProp = 'textContent';
      errorStack[textProp] = window.onerror.__stack__;
    }
    // Set window geometry
    const setFatalErrorGeometry = function () {
      Byond.winset(Byond.windowId, {
        titlebar: true,
        'is-visible': true,
        'can-resize': true,
      });
    };
    setFatalErrorGeometry();
    setInterval(setFatalErrorGeometry, 1000);
  }
  // Send logs to the game server
  if (Byond.strictMode) {
    Byond.sendMessage({
      type: 'log',
      fatal: 1,
      message: stack,
    });
  } else if (window.onerror.errorCount <= 1) {
    stack += '\nWindow is in non-strict mode, future errors are suppressed.';
    Byond.sendMessage({
      type: 'log',
      message: stack,
    });
  }
  // Short-circuit further updates
  if (Byond.strictMode) {
    window.update = function () {};
    window.update.queue = [];
  }
  // Prevent default action
  return true;
};

// Catch unhandled promise rejections
window.onunhandledrejection = function (e) {
  let msg = 'UnhandledRejection';
  if (e.reason) {
    msg += ': ' + (e.reason.message || e.reason.description || e.reason);
    if (e.reason.stack) {
      e.reason.stack = `UnhandledRejection: ${e.reason.stack}`;
    }
  }
  window.onerror(msg, null, null, null, e.reason);
};

// Helper for augmenting stack traces on fatal errors
window.__augmentStack__ = function (stack, error) {
  return `${stack}\nUser Agent: ${navigator.userAgent}`;
};

// Incoming message handling
// ------------------------------------------------------

// Message handler
window.update = function (rawMessage) {
  // Push onto the queue (active during initialization)
  if (window.update.queueActive) {
    window.update.queue.push(rawMessage);
    return;
  }
  // Parse the message
  const message = Byond.parseJson(rawMessage);
  // Notify listeners
  const listeners = window.update.listeners;
  for (let i = 0; i < listeners.length; i++) {
    listeners[i](message.type, message.payload);
  }
};

// Properties and variables of this specific handler
window.update.listeners = [];
window.update.queue = [];
window.update.queueActive = true;
window.update.flushQueue = function (listener) {
  // Disable and clear the queue permanently on short delay
  if (window.update.queueActive) {
    window.update.queueActive = false;
    if (window.setTimeout) {
      window.setTimeout(() => {
        window.update.queue = [];
      }, 0);
    }
  }
  // Process queued messages on provided listener
  const queue = window.update.queue;
  for (let i = 0; i < queue.length; i++) {
    const message = Byond.parseJson(queue[i]);
    listener(message.type, message.payload);
  }
};

window.replaceHtml = function (inline_html) {
  const children = document.body.childNodes;

  for (let i = 0; i < children.length; i++) {
    if (children[i].nodeValue == ' tgui:inline-html-start ') {
      while (children[i].nodeValue != ' tgui:inline-html-end ') {
        children[i].remove();
      }
      children[i].remove();
    }
  }

  document.body.insertAdjacentHTML(
    'afterbegin',
    `<!-- tgui:inline-html-start -->${inline_html}<!-- tgui:inline-html-end -->`
  );
};
