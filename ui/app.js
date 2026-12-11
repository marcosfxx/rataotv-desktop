(function () {
  'use strict';

  var internals = window.__TAURI_INTERNALS__;
  var invoke = internals && typeof internals.invoke === 'function'
    ? function (command, args) {
        try {
          return Promise.resolve(internals.invoke(command, args || {}));
        } catch (error) {
          return Promise.reject(error);
        }
      }
    : null;

  var form = document.getElementById('connectForm');
  var input = document.getElementById('serverUrl');
  var connectButton = document.getElementById('connectButton');
  var resetButton = document.getElementById('resetButton');
  var status = document.getElementById('status');
  var savedBadge = document.getElementById('savedBadge');
  var recents = document.getElementById('recents');
  var recentList = document.getElementById('recentList');
  var recentsCount = document.getElementById('recentsCount');
  var appVersion = document.getElementById('appVersion');
  var runtimeBadge = document.getElementById('runtimeBadge');
  var cacheDir = document.getElementById('cacheDir');
  var cacheHint = document.getElementById('cacheHint');
  var cacheStatus = document.getElementById('cacheStatus');
  var saveCacheButton = document.getElementById('saveCacheButton');
  var field = input ? input.closest('.field') : null;

  var DEFAULT_SERVER = 'http://100.102.171.2:5173';
  var resetArmed = false;
  var resetTimer = null;

  function normalizeServer(raw) {
    if (typeof raw !== 'string') {
      return null;
    }

    var value = raw.trim();
    if (!value || value.length > 2048) {
      return null;
    }

    var url;
    try {
      url = new URL(value);
    } catch (error) {
      return null;
    }

    if (url.protocol !== 'http:' && url.protocol !== 'https:') {
      return null;
    }
    if (!url.hostname) {
      return null;
    }
    if (url.username || url.password) {
      return null;
    }

    var base = url.protocol + '//' + url.host;
    var path = url.pathname.replace(/\/+$/, '');
    return base + path;
  }

  function setStatus(kind, message) {
    if (!status) {
      return;
    }
    status.className = message ? 'status is-' + kind : 'status';
    status.textContent = message || '';
  }

  function setInvalid(invalid) {
    if (field) {
      field.classList.toggle('is-invalid', Boolean(invalid));
    }
    if (input) {
      input.setAttribute('aria-invalid', invalid ? 'true' : 'false');
    }
  }

  function setLoading(loading) {
    if (!connectButton) {
      return;
    }
    connectButton.disabled = Boolean(loading);
    connectButton.classList.toggle('is-loading', Boolean(loading));
    var label = connectButton.querySelector('.button-label');
    if (label) {
      label.textContent = loading ? 'Abrindo RatãoTV…' : 'Abrir RatãoTV';
    }
  }

  function focusSoon(element) {
    if (!element) {
      return;
    }
    window.requestAnimationFrame(function () {
      element.focus();
    });
  }

  function disarmReset() {
    resetArmed = false;
    if (resetTimer) {
      window.clearTimeout(resetTimer);
      resetTimer = null;
    }
    if (resetButton) {
      resetButton.textContent = 'Esquecer servidor salvo';
      resetButton.classList.remove('is-armed');
    }
  }

  function renderRecents(list) {
    if (!recents || !recentList) {
      return;
    }

    var items = Array.isArray(list) ? list.filter(function (value) {
      return typeof value === 'string' && value.length > 0;
    }) : [];

    recentList.textContent = '';
    recents.hidden = items.length === 0;

    if (recentsCount) {
      recentsCount.textContent = items.length === 0
        ? ''
        : items.length + (items.length === 1 ? ' servidor' : ' servidores');
    }

    items.forEach(function (value) {
      var button = document.createElement('button');
      button.type = 'button';
      button.className = 'recent-button';
      button.title = 'Usar ' + value;
      button.setAttribute('aria-label', 'Usar o servidor ' + value);
      var label = document.createElement('span');
      label.textContent = value;
      button.appendChild(label);
      button.addEventListener('click', function () {
        if (input) {
          input.value = value;
          setInvalid(false);
          input.focus();
          input.setSelectionRange(value.length, value.length);
        }
        setStatus('info', 'Servidor selecionado. Clique em “Abrir RatãoTV” para entrar.');
      });
      recentList.appendChild(button);
    });
  }

  function applyConfig(view) {
    if (!view || typeof view !== 'object') {
      return;
    }

    var savedServer = typeof view.serverUrl === 'string' ? view.serverUrl : null;

    if (appVersion && view.appVersion) {
      appVersion.textContent = String(view.appVersion);
    }

    if (runtimeBadge && view.platform) {
      runtimeBadge.textContent = 'TAURI · ' + String(view.platform).toUpperCase();
    }

    if (cacheDir) {
      cacheDir.value = view.cacheDir || view.defaultCacheDir || '';
    }
    if (cacheHint && view.defaultCacheDir) {
      cacheHint.textContent = 'Padrão do Windows: ' + view.defaultCacheDir + '. O cache de imagens, players e páginas fica nesta pasta; alterações valem no próximo início do app.';
    }

    if (input) {
      input.value = savedServer || DEFAULT_SERVER;
    }

    if (savedBadge) {
      savedBadge.hidden = !savedServer;
    }

    if (resetButton) {
      resetButton.hidden = !savedServer;
    }

    renderRecents(view.recent);

    if (savedServer) {
      setStatus('success', 'Servidor salvo: ' + savedServer);
      focusSoon(connectButton);
    } else {
      focusSoon(input);
    }
  }

  function handleFailure(error) {
    var message = error && error.message ? error.message : String(error || '');
    if (!message || message === '[object Object]') {
      message = 'Não foi possível concluir a operação.';
    }
    setLoading(false);
    setStatus('error', message);
  }

  function connect(rawUrl) {
    if (!invoke) {
      setStatus('error', 'Abra esta tela pelo aplicativo RatãoTV para conectar.');
      return;
    }

    var normalized = normalizeServer(rawUrl);
    if (!normalized) {
      setInvalid(true);
      setStatus('error', 'URL inválida. Use http:// ou https://, sem usuário ou senha.');
      focusSoon(input);
      return;
    }

    setInvalid(false);
    setStatus('info', 'Validando servidor…');
    setLoading(true);

    invoke('connect_server', { url: normalized })
      .then(function (view) {
        applyConfig(view);
        setStatus('success', 'Abrindo ' + normalized + '…');
        // A navegação acontece no Rust; mantemos o estado de carregamento até
        // que a página remota substitua esta tela.
      })
      .catch(handleFailure);
  }

  if (form) {
    form.addEventListener('submit', function (event) {
      event.preventDefault();
      connect(input ? input.value : '');
    });
  }

  if (input) {
    input.addEventListener('input', function () {
      setInvalid(false);
      if (status && status.classList.contains('is-error')) {
        setStatus('', '');
      }
    });
  }

  Array.prototype.forEach.call(document.querySelectorAll('[data-url]'), function (button) {
    button.addEventListener('click', function () {
      if (!input) {
        return;
      }
      input.value = button.getAttribute('data-url') || '';
      setInvalid(false);
      input.focus();
      input.setSelectionRange(input.value.length, input.value.length);
      setStatus('', '');
    });
  });

  if (resetButton) {
    resetButton.addEventListener('click', function () {
      if (!invoke) {
        setStatus('error', 'Abra esta tela pelo aplicativo RatãoTV.');
        return;
      }

      if (!resetArmed) {
        resetArmed = true;
        resetButton.textContent = 'Confirmar remoção do servidor';
        resetButton.classList.add('is-armed');
        resetTimer = window.setTimeout(disarmReset, 4000);
        return;
      }

      disarmReset();
      resetButton.disabled = true;

      invoke('reset_server')
        .then(function (view) {
          if (savedBadge) {
            savedBadge.hidden = true;
          }
          if (resetButton) {
            resetButton.hidden = true;
            resetButton.disabled = false;
          }
          renderRecents(view && view.recent);
          setStatus('success', 'Servidor esquecido. A URL permanece no campo para reconectar.');
          focusSoon(input);
        })
        .catch(function (error) {
          resetButton.disabled = false;
          handleFailure(error);
        });
    });
  }

  if (saveCacheButton) {
    saveCacheButton.addEventListener('click', function () {
      if (!invoke) {
        if (cacheStatus) cacheStatus.textContent = 'Abra esta tela pelo aplicativo RatãoTV.';
        return;
      }
      saveCacheButton.disabled = true;
      if (cacheStatus) cacheStatus.textContent = 'Validando pasta…';
      invoke('set_cache_dir', { path: cacheDir ? cacheDir.value : '' })
        .then(function (view) {
          applyConfig(view);
          if (cacheStatus) cacheStatus.textContent = 'Pasta salva. Reinicie o app para aplicar o novo cache.';
        })
        .catch(function (error) {
          if (cacheStatus) cacheStatus.textContent = error && error.message ? error.message : 'Não foi possível salvar a pasta.';
        })
        .finally(function () { saveCacheButton.disabled = false; });
    });
  }

  if (!invoke) {
    setStatus('error', 'Abra esta tela pelo aplicativo RatãoTV para conectar.');
    if (connectButton) {
      connectButton.disabled = true;
    }
  }

  if (invoke) {
    invoke('get_config')
      .then(applyConfig)
      .catch(function () {
        if (input) {
          input.value = DEFAULT_SERVER;
        }
        focusSoon(input);
      });
  } else if (input) {
    input.value = DEFAULT_SERVER;
    if (cacheDir) cacheDir.value = 'D:\\RatãoTV\\cache';
    if (cacheHint) cacheHint.textContent = 'No app real, o padrão é o cache do usuário do Windows. Você pode apontar para outro disco, como D:\\RatãoTV\\cache.';
  }
})();
