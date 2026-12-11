# RatãoTV Desktop (Windows)

App desktop em **Tauri v2 + Rust** para abrir o site hospedado do RatãoTV em uma
janela nativa. A interface embutida neste diretório é apenas a tela de
configuração/launcher; o app em si carrega o site real do servidor configurado.

> **Status:** o código e as configurações foram escritos para Tauri v2, mas
> **não foram compilados neste ambiente**. Não há Rust/Cargo instalado aqui e
> Linux não gera um `.exe`/`.msi` do Windows. Compile e teste em um Windows
> 10/11 real (ou em CI Windows) antes de distribuir.

## Por que carregar o site e não a API?

O RatãoTV usa cookies HttpOnly de mesma origem (sessão IPTV, conta e progresso).
Um shell nativo que chamasse a API de outra origem não teria esses cookies.
Por isso o app:

1. mostra uma tela local de configuração chamada `apps/desktop/ui/`;
2. valida e salva a URL do servidor;
3. navega a **mesma webview** para essa URL com `?app=desktop`.

Assim o site roda exatamente como no navegador, na origem correta, e mantém
login, sessão IPTV, histórico e cookies de OAuth já existentes.

## Requisitos (Windows)

- Windows 10/11 x64.
- [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)
  (o instalador usa o bootstrapper; normalmente já vem no Windows 11).
- Node.js 20+.
- Rust stable (`rustup`) com toolchain `stable-x86_64-pc-windows-msvc`.
  As versões atuais de `tauri`/`tauri-plugin-window-state` exigem **Rust 1.94+**
  (confira `rustc --version` e rode `rustup update stable`).
- Visual Studio 2022 Build Tools com **Desktop development with C++** e Windows SDK.
- Acesso ao servidor RatãoTV pela rede/VPN usada pela máquina.

## Comandos

Dentro de `apps/desktop`:

```powershell
npm install
npm run tauri dev
npm run tauri build
```

- `npm run tauri dev` abre o app em modo desenvolvimento (devtools habilitado).
- `npm run tauri build` gera os instaladores NSIS e MSI em
  `src-tauri/target/release/bundle/`.
- `npm run build:nsis` e `npm run build:msi` geram apenas um dos formatos.

Também existem `npm run dev` e `npm run build` como atalhos para os mesmos
comandos do CLI.

### Saída esperada do build

```
src-tauri/target/release/bundle/nsis/RatãoTV_1.0.3_x64-setup.exe
src-tauri/target/release/bundle/msi/RatãoTV_1.0.3_x64_pt-BR.msi
```

Os nomes podem variar conforme o WiX/NSIS e o idioma configurado. O MSI está
configurado com `pt-BR` (suportado pelo manifesto de idiomas do WiX do Tauri);
se o toolchain local não tiver esse idioma, remova
`bundle.windows.wix.language` ou use `en-US`.

### Linux/macOS

Não é possível produzir um executável Windows funcional a partir deste
ambiente Linux. O caminho recomendado é compilar em Windows ou usar uma matriz
de CI `windows-latest`. Cross-compile de Tauri para Windows não é suportado de
forma oficial.

## Cache local (por usuário do Windows)

A tela de configuração tem **Pasta de cache do app**. O padrão é o diretório de cache por usuário do Windows (`%LOCALAPPDATA%\br.com.rataotv.desktop\cache`), nunca uma pasta fixa no C:. Você pode apontar para outro disco (ex.: `D:\RatãoTV\cache`); a pasta é criada e validada, e a mudança vale no próximo início do app.

Esse cache é do WebView2 (páginas, imagens, players). O cache de torrents/IPTV/ffmpeg fica no servidor que hospeda o backend, porque é ele que baixa e transmite os arquivos. Em uma instalação local, o admin define essa pasta em **Admin → Torrent**.

## O que o shell faz

- **Single instance:** abrir o app de novo foca a janela existente.
- **Window state:** lembra tamanho/posição; mínimo de **1024×640**.
- **Tema escuro** e título `RatãoTV`.
- **Bandeja do sistema** com `Abrir`, `Recarregar`, `Tela cheia`, separador e `Sair`.
  Clique esquerdo no ícone também abre/foca a janela.
- **Atalhos:** `F11` alterna tela cheia, `Ctrl+R` recarrega, `Esc` sai da tela
  cheia **somente quando ela está ativa**.
- **Links externos:** qualquer navegação http(s) para fora da origem configurada
  é aberta no navegador padrão. Links de mesma origem com `target="_blank"` são
  abertos na própria janela para preservar cookies.
- **Devtools desabilitadas em release** (`devtools(cfg!(debug_assertions))`).
- **Configuração persistida** em JSON no diretório de configuração do app:
  `%APPDATA%\br.com.rataotv.desktop\config.json` (o caminho é o retornado por
  `app_config_dir` do Tauri).

O arquivo tem este formato:

```json
{
  "serverUrl": "https://app.rataotv.example",
  "recent": [
    "https://app.rataotv.example",
    "http://localhost:3001"
  ],
  "updatedAt": 1760000000
}
```

A URL é normalizada no Rust e no JS: apenas `http://` ou `https://`, com host,
sem usuário/senha, sem query/fragment e sem barra final. O histórico mantém até
6 servidores.

## Comandos Tauri

| Comando | O que faz |
| --- | --- |
| `get_config` | Retorna `serverUrl`, recentes, versão, plataforma e estado de tela cheia. |
| `connect_server(url)` | Valida/normaliza, salva, atualiza recentes e navega para `url?app=desktop`. |
| `reset_server` | Remove o servidor ativo (mantém os recentes). |
| `reload_app` | Recarrega a webview principal. |
| `toggle_fullscreen` | Alterna a tela cheia nativa e retorna o novo estado. |
| `is_fullscreen` | Consulta o estado nativo (usado pelo script injetado). |
| `open_external(url)` | Abre link externo no navegador; mesma origem navega no app. |

Os comandos de app não dão acesso a arquivos. As permissões próprias ficam em
`src-tauri/permissions/*.toml` e são registradas no `build.rs` via
`AppManifest::commands`:

- `allow-shell-config` — `get_config`, `connect_server`, `reset_server`
  (somente a tela local de configuração);
- `allow-shell-runtime` — `reload_app`, `toggle_fullscreen`, `is_fullscreen`,
  `open_external` (tela local e site configurado).

A capability remota (`src-tauri/capabilities/remote.json`) libera IPC apenas
para o site configurado, concede `core:window:allow-is-fullscreen` e apenas o
conjunto `allow-shell-runtime`. O site remoto **não** pode ler nem trocar a
configuração do servidor. Não há plugin de filesystem/shell instalado.

Como a URL do servidor é escolhida em runtime, o padrão `remote.urls` precisa
ser amplo (`http://*:*`, `https://*:*`); a proteção real contra origens
inesperadas é a política de navegação. Ainda assim, a capability remota expõe
apenas comandos inofensivos de shell — nunca configuração, arquivos ou shell do
sistema.

## Política de navegação

`on_navigation` permite:

- assets locais do Tauri (`tauri://`, `tauri.localhost`, `ipc`, `about:blank`);
- exatamente a origem configurada (`scheme` + host + porta);
- se o servidor tiver um caminho base (ex.: `https://host/ratao`), somente esse
  prefixo de caminho.

Ao detectar `http(s)` externo (OAuth, YouTube, Twitch, Kick, documentação), o
link é enviado ao navegador do sistema e a navegação na janela é cancelada.
`window.open` também é interceptado pelo script injetado.

### Limitação conhecida: servidor inacessível

Se a URL for válida mas o servidor estiver fora do ar, o WebView2 mostra a
página de erro dele e não há botão “voltar” dentro do site. Feche e reabra o
app para retornar à tela de configuração; a URL salva e os recentes continuam
disponíveis. Um health check nativo antes de navegar pode ser adicionado em
uma versão futura.

### Limitação conhecida: OAuth de conexões

O fluxo `/api/connections/<plataforma>/start` redireciona para o provedor
externo. Como a política abre domínios externos no navegador do sistema, o
callback OAuth acontece fora da webview e pode não concluir o vínculo da conta
lá dentro. Para vincular contas, use o site no navegador ou trate esse fluxo em
uma versão futura (deep link/loopback). Isso precisa ser validado com o backend
real; não foi testado neste ambiente.

## Atualizações (placeholder)

O `tauri-plugin-updater` está registrado no Rust e o bloco `plugins.updater` do
`tauri.conf.json` está vazio (`pubkey` vazio, `endpoints` vazios,
`createUpdaterArtifacts: false`). Nenhuma verificação automática é feita hoje.

Para habilitar:

1. Gere as chaves:
   ```powershell
   npm run tauri signer generate -- -w $env:USERPROFILE\.tauri\rataotv.key
   ```
2. Publique a chave **pública** em `bundle > plugins > updater > pubkey`.
3. Defina `bundle.createUpdaterArtifacts: true`.
4. Configure `endpoints` HTTPS (por exemplo, um JSON estático com
   `version`, `platforms.windows-x86_64.url` e `.signature`).
5. No build, exporte `TAURI_SIGNING_PRIVATE_KEY` e
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (nunca comite a chave privada; `.env`
   não é lido pelo bundler).
6. Adapte a UI de atualização (o plugin não está plugado em nenhuma tela).

Sem assinatura o updater do Tauri não instala atualizações. Guarde a chave
privada com cuidado: perdê-la impede atualizar instalações existentes.

## Empacotamento e assinatura de código

- `bundle.targets`: `["nsis", "msi"]`.
- NSIS em modo `currentUser` (não exige administrador).
- MSI via WiX, com `publisher` e idioma `pt-BR`.
- WebView2: `downloadBootstrapper` silencioso.
- O executável gerado **não é assinado**. Windows SmartScreen vai avisar. Para
  produção, configure um certificado EV/OV:
  - `bundle.windows.certificateThumbprint`, ou
  - `bundle.windows.signCommand` para um provedor de assinatura.
- O updater exige assinatura própria (`tauri signer`), separada da assinatura
  Authenticode do instalador.

## Ícones

Os ícones em `src-tauri/icons/` foram gerados a partir de
`public/assets/app-icon.png` (script temporário com decodificação PNG em
Python, já removido). Inclui `32x32.png`, `128x128.png`, `128x128@2x.png`,
`icon.png` e `icon.ico` (16–256 px). Para trocar, rode no Windows:

```powershell
npm run tauri icon ..\..\public\assets\app-icon.png
```

Isso sobrescreve `src-tauri/icons/` com o conjunto completo, incluindo `.icns`.

## Checklist de teste em Windows real

- [ ] Primeira execução mostra a tela de configuração sem erros de CSP.
- [ ] `http://localhost:3001` conecta e o site carrega com `?app=desktop`.
- [ ] Login por conta funciona e persiste após fechar/reabrir o app.
- [ ] Sessão IPTV (`/api/iptv/session`) e histórico `/saimo` funcionam.
- [ ] Reiniciar o app mantém a URL, o tamanho e a posição da janela.
- [ ] Abrir o app uma segunda vez foca a instância existente.
- [ ] Bandeja: Abrir, Recarregar, Tela cheia e Sair funcionam.
- [ ] `F11` alterna tela cheia; `Esc` só sai quando está em tela cheia.
- [ ] `Ctrl+R` recarrega sem abrir o menu do navegador.
- [ ] Links `target="_blank"` externos abrem no navegador padrão.
- [ ] Links `target="_blank"` de mesma origem (admin, evento) ficam no app.
- [ ] Vídeos HLS (hls.js) e mpegts.js tocam no WebView2.
- [ ] Controles de volume, PiP e tela cheia da plataforma funcionam.
- [ ] Instaladores NSIS e MSI instalam/desinstalam corretamente.
- [ ] SmartScreen e assinatura avaliados antes da distribuição.
- [ ] Atualização assinada testada em uma VM descartável, se habilitada.

## Estrutura

```
apps/desktop/
├── package.json              # scripts do @tauri-apps/cli
├── ui/                       # tela local de configuração (vanilla HTML/CSS/JS)
│   ├── index.html
│   ├── styles.css
│   ├── app.js
│   └── brand-icon.png
└── src-tauri/
    ├── Cargo.toml
    ├── build.rs
    ├── tauri.conf.json
    ├── injected.js           # F11 / Ctrl+R / Esc / links externos
    ├── capabilities/
    │   ├── default.json      # conteúdo local
    │   └── remote.json       # site configurado
    ├── permissions/
    │   ├── config.toml       # ACL de configuração (só tela local)
    │   └── runtime.toml      # ACL de atalhos do shell
    ├── icons/                # PNGs + ICO
    └── src/
        ├── main.rs
        └── lib.rs
```
