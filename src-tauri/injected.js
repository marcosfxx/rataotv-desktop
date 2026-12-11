/*
 * RatãoTV desktop shell — injected at document start into every top-level
 * navigation of the main webview.
 *
 * Responsibilities:
 *  - F11 toggles native fullscreen; Esc only exits fullscreen when active.
 *  - Ctrl+R reloads the embedded site.
 *  - target="_blank" and window.open() links open in the system browser,
 *    except same-origin links which stay in the app so auth cookies survive.
 *
 * The shell commands are app-level Tauri commands gated by
 * `allow-shell-runtime` in the remote capability. They never expose filesystem
 * access or the saved server configuration.
 */
(function () {
  'use strict';

  if (window.__RATAOTV_SHELL__) {
    return;
  }

  var attempts = 0;

  function boot() {
    var internals = window.__TAURI_INTERNALS__;
    if (!internals || typeof internals.invoke !== 'function') {
      // Tauri normally injects its internals before user scripts. Retry
      // briefly to be resilient to webview-specific ordering.
      attempts += 1;
      if (attempts < 40) {
        window.setTimeout(boot, 50);
      }
      return;
    }

    window.__RATAOTV_SHELL__ = true;

    function invoke(command, args) {
      try {
        return internals.invoke(command, args || {});
      } catch (error) {
        return Promise.reject(error);
      }
    }

    var fullscreen = false;

    invoke('is_fullscreen')
      .then(function (value) {
        fullscreen = Boolean(value);
      })
      .catch(function () {});

    window.addEventListener('rataotv:fullscreen', function (event) {
      fullscreen = Boolean(event && event.detail);
    });

    function toggleFullscreen() {
      return invoke('toggle_fullscreen')
        .then(function (value) {
          fullscreen = Boolean(value);
        })
        .catch(function () {});
    }

    window.addEventListener(
      'keydown',
      function (event) {
        var key = event.key;
        var ctrl = event.ctrlKey || event.metaKey;

        if (key === 'F11') {
          event.preventDefault();
          event.stopPropagation();
          toggleFullscreen();
          return;
        }

        if (ctrl && !event.altKey && !event.shiftKey && (key === 'r' || key === 'R')) {
          event.preventDefault();
          event.stopPropagation();
          invoke('reload_app').catch(function () {});
          return;
        }

        if (key === 'Escape' && fullscreen) {
          event.preventDefault();
          event.stopPropagation();
          toggleFullscreen();
        }
      },
      true
    );

    var protocol = window.location.protocol;
    var host = window.location.hostname;
    var isLocalShell = protocol === 'tauri:' || host === 'tauri.localhost';
    var isSite = (protocol === 'http:' || protocol === 'https:') && !isLocalShell;

    if (!isSite) {
      return;
    }

    document.addEventListener(
      'click',
      function (event) {
        var target = event.target;
        var anchor = target && target.closest ? target.closest('a[href]') : null;
        if (!anchor || anchor.target !== '_blank') {
          return;
        }
        if (event.defaultPrevented) {
          return;
        }
        if (typeof event.button === 'number' && event.button !== 0) {
          return;
        }

        var href = anchor.href;
        if (!href) {
          return;
        }

        var parsed;
        try {
          parsed = new URL(href, window.location.href);
        } catch (error) {
          return;
        }

        event.preventDefault();
        event.stopPropagation();

        if (parsed.origin === window.location.origin) {
          window.location.assign(parsed.href);
        } else if (parsed.protocol === 'http:' || parsed.protocol === 'https:') {
          invoke('open_external', { url: parsed.href }).catch(function () {});
        }
      },
      true
    );

    var nativeOpen = window.open;
    window.open = function (url, target, features) {
      if (typeof url === 'string' && url.length > 0) {
        var parsed = null;
        try {
          parsed = new URL(url, window.location.href);
        } catch (error) {
          parsed = null;
        }

        if (parsed) {
          if (parsed.origin === window.location.origin) {
            window.location.assign(parsed.href);
            return null;
          }
          if (parsed.protocol === 'http:' || parsed.protocol === 'https:') {
            invoke('open_external', { url: parsed.href }).catch(function () {});
            return null;
          }
        }
      }

      return nativeOpen ? nativeOpen.call(window, url, target, features) : null;
    };
  }

  boot();
})();
