# UI, acessibilidade e visualizadores

Revisado em 2026-10-21 por migração documental. [Índice](README.md).
Contratos abaixo são requisitos; cobertura parcial não significa validação integral.

## Biblioteca e importação

- Importação local: alvo por teclado com estados vazio/loading/erro/importação; progresso/cancelamento/resumo em `role="status"`/`aria-live`. Playlist online não oferece drop local.
- `Escolher pasta`: diálogo nativo em Tauri, `webkitdirectory` só fora dele; cancelamento silencioso, caminho ausente pelo toast existente.

## Regras visuais e acessibilidade

- Marca lateral: `public/vibedeck-logo.png` transparente, `object-fit: contain`. Ícone Windows mantém badge circular de alto contraste.
- Faixa atual preserva índice estável, badge, favorito, duração e grid; marcador dentro da borda. Estados normal/current paused/current playing/hover/focus/reduced-motion; `aria-current="true"` e anúncio de play/pause.
- Não aninhar elementos interativos: ação da faixa, favorito e capa têm comportamento de teclado separado. Clique/teclado da capa real não inicia playback; fallback decorativo não abre viewer.
- Modais/settings: semântica de diálogo, Escape e focus-visible; foco gerenciado e restaurado. Acessibilidade completa de settings ainda é lacuna.
- Overlays ficam na região de conteúdo dona e visíveis até resposta terminal. Tooltips não capturam ponteiro, escapam stacking contexts e são limitados ao viewport.
- Background visualizer é fixo e não participa do layout da playlist.
- `TrackArtworkViewer`: props `track`/`origin`, evento `close`, Teleport para body, trava scroll, trap de Tab, restaura foco na capa; fecha por Escape/backdrop/botão. Anima do retângulo de origem para card glass de até 450 px, arte quadrada viewport-safe (imagem atualmente até 380 px), backdrop blur/dim, tema claro próprio.
- Tilt/gloss: coordenadas normalizadas/clamp, suavização por um RAF; reduced-motion desliga tilt/transform de abertura/lift. Testes em `src/components/track-artwork-viewer.test.ts`.
- Controles numéricos sempre limitados. Serpents: grupos Cobras/Iluminação só em `kind="serpents"`, fieldsets/select/range/button nativos; painel geral possui scroll, canvas não tem overlay interativo. Preferências Rust revisionadas são fonte compartilhada.

## Componentes e cobertura

| Componente | Responsabilidade / cobertura |
|---|---|
| `VisualizerCanvas` | Canvas, histórico e inspeção; runtime Canvas ainda necessário |
| `VisualizerControls` | Grupos/limites/overflow; `visualizer-controls.test.ts` |
| `FrequencyRangeControl` | Min/max e handles cruzados; teste dedicado pendente |
| `VisualizerPicker` | Seleção/preview/responsividade; interação pendente |
| `PlaylistLoadingOverlay` | Bloqueio até terminal; `playlist-loader.test.ts` |
| `PlaylistShuffleButton` | Shuffle vazio/único/habilitado; interação pendente |
| `TrackArtworkViewer` | Modal/tilt/octantes/foco/reduced-motion; testes dedicados |
| `PlayerSandboxFrame` | Teste manual isolado; testes dedicados e de diagnóstico/bridge |

## Sandbox de diagnóstico

- Debug de sessão separado: `public/session-debug.html`, iniciado por `npm run session:debug`, sem montar a UI principal. Botões nativos, foco visível, status anunciado, confirmação antes de substituir snapshot e controles desabilitados durante cada operação. Não é o sandbox de playback abaixo; roteiro e limites em [validação](validation.md). Validação visual/teclado em Tauri ainda pendente.

- Apenas em settings Developer com modo developer ativo. `srcdoc`, `sandbox="allow-scripts"`, sem allow-same-origin/autoplay; CSP nega rede/mídia. Sem Tauri, cookies ou sessão dentro do iframe.
- Mensagem de request contém só versão e ID válido de 11 caracteres. Host valida schema, `event.source`/WindowProxy exato, conexão e busy; usa fluxo normal de ativação. Substitui fila e pode emitir som: nunca disparar automaticamente, não persistir ID.
- Host só retransmite diagnóstico allowlistado da mesma ativação; snapshot antigo não é atual. `safeSummary` redige texto inseguro; fallback de erro usa código/etapa fixos, nunca erro cru.
- Cobertura: `player-sandbox-frame.test.ts`, `player-diagnostic.test.ts`, `google-sync.test.ts`.

## Contrato dos visualizadores

- Analyzer: callback CPAL, rustfft de 2048 amostras/hop 1024, 32 bandas normalizadas (~21,3 ms a 48 kHz / 23,2 ms a 44,1 kHz).
- Aquisição separada do render: polling Tauri 33 ms, no máximo um `get_audio_levels` pendente; render em RAF, alvo 60 FPS/16,67 ms.
- Spectrograma: captura configurável (default 20 ms), histórico limitado a 10 s; não copiar histórico por frame nem reescrever timestamps ao mudar cadência.
- `active` reage ao áudio; paused/idle têm ambient sutil sem inventar níveis/histórico. Limpar níveis/colunas anteriores ao pausar/sem faixa. Reduced-motion desliga ambient e renderiza uma vez.
- Instâncias invisíveis renderizam uma vez e param RAF. Cache de contexto/gradientes quantizados, buffers de pontos reutilizados. DPR Canvas até 1,5; Serpents3D default/cap 1,25; `getStats()` expõe último/médio/máximo e orçamento.
- Barras: verde até 50% da altura, transição suave ao vermelho entre 51–100%, vermelho só no topo, nunca overlay sólido.
- Tooltip hoje estima bandas log 20 Hz–24 kHz; preferir limites/sample rate reais do analyzer. Canvas inspecionável requer wrapper acessível/equivalente de teclado.
- Riscos não resolvidos: FFT/alocações no callback, latência do polling, smoothing inconsistente, globals por faixa, draw por célula; FPS sustentado em GPU real não medido. A antiga afirmação “decoder sempre espera download completo” não descreve o GrowingReader incremental atual.
- Procedimento de teste: [validação](validation.md).
- Logs (modo desenvolvedor): drawer em tela cheia (100vw x 100dvh) que sobe de baixo, aberto pelo botao `Logs` do cabecalho; Esc fecha e devolve o foco. Fluxo cronologico (mais antigo em cima) que segue o fim enquanto o leitor esta no fim; rolar para cima pausa e mostra `N novos`. Filtros: busca, nivel e fontes (chips com contagem). Linha expande para detalhes/copiar. Sem botao Limpar (o buffer de 2000 eventos gira sozinho); Copiar e Exportar no lugar. Aba `Janelas` lista WebViews.
- Niveis de log: debug, info, warn, error. O filtro e por severidade minima (Tudo, Info+, Avisos+, Erros). O backend infere o nivel pela mensagem (warn: retry/fallback/stale/skipped/blocked/incomplete/renew; debug: snapshot/hydrated) e um nivel explicito em `writeAppLog`/`logUi(msg, level)` vence a inferencia.
- Favoritos: persistidos no nativo (`favorites.json`), uma entrada por fonte + id. A UI deriva tres listas da mesma fonte: `favorites` (Global), `favorites-local` e `favorites-youtube`; nao aceitam importacao nem configuracao. Favoritar atualiza a tela na hora e confirma com o nativo (o ultimo toque vence; falha reverte e avisa). Faixa local favoritada cuja copia foi apagada continua listada como indisponivel.
- Fontes (tela): hub de bibliotecas locais (cards com faixas e tamanho; criar, renomear, excluir, importar aqui), banner de arquivos sem uso com revisao antes de apagar, cards dos tres favoritos e estado da conta do YouTube. Dialogos com semantica de dialogo, foco no campo, Esc fecha e devolve o foco, validacao de nome igual a do nativo. A barra lateral agrupa FAVORITOS, BIBLIOTECAS LOCAIS e YOUTUBE MUSIC; `Todas as locais` e a visao agregada. Pasta escolhida no seletor vira biblioteca com o nome dela (subpastas opcionais); soltar arquivos sobre uma biblioteca importa para ela.
- Indisponibilidade: `unavailableReason` (`signed-out`, `file-missing`) em `LibraryItem`, com `isTrackUnavailable`/`playableTracks` em `services/track-availability.ts`. Faixa indisponivel continua listada (esmaecida, selo e dica), fica fora de toda fila (proxima, anterior, repeticao, aleatorio) e nao inicia por clique. Favoritos do YouTube ficam listados com `signed-out` enquanto a conta nao esta conectada e voltam ao reconectar.
- Sair da conta: o nativo apaga sessao e catalogo de playlists (inclui `.bak`, `.tmp`, `.corrupt-*`); o app limpa busca, cache de carga e, se tocava do YouTube, para o audio. Ao abrir, o catalogo em cache so e mostrado com sessao valida.
- Login do YouTube Music: a espera (`services/youtube-login.ts`) aguarda 1,5 s antes da primeira checagem e tolera ate 8 erros seguidos de "janela ainda nao pronta" (`youtube_cookie_capture_*`); janela fechada ou outro erro encerra na hora com mensagem propria, e o app nao abre uma segunda janela depois de um login cancelado. Logs em `youtube-auth`: inicio, janela aberta, retentativas (aviso), progresso a cada 30 s, conectado ou falha com codigo e tempo. Codigos nativos nunca levam URL, cookie ou conta.
- Login: cookies de dominio (`.youtube.com`) e de host (`youtube.com`) com o mesmo nome e caminho sao cookies distintos e ambos sao mantidos; so identidade igual (incluindo host_only) com valor diferente continua falhando (`youtube_session_ambiguous_cookie`), com um registro dos atributos em conflito (nome, dominio, caminho, flags; nunca valores). A espera nao encerra por erros de conteudo de cookie (ambiguo/invalido): segue ate o limite de tempo e entao reporta o codigo.
- Login: copias do mesmo cookie (mesma identidade e mesmo valor) que so diferem em validade ou flags, sobras de sessoes anteriores, sao mescladas: vale a Secure e, entre elas, a de maior validade. So valores diferentes sob a mesma identidade falham como ambiguos (o log mostra atributos em conflito, nunca valores).
- Login: cookies de autenticacao (SAPISID, SID, __Secure-*PSID*, LOGIN_INFO etc.) com copias de valores diferentes continuam reprovando a captura. Qualquer outro cookie (ex.: `__Secure-YNID`, `VISITOR_INFO1_LIVE`) com copias divergentes e descartado inteiro, nao enviado, e o log lista so os nomes descartados.
- Fontes (organizacao): a tela abre com um card por fonte (Biblioteca local, YouTube Music, Favoritos) em formato de abas (setas, Home e End navegam; a escolha fica salva) e lista abaixo o conteudo da fonte escolhida. O bloco FONTES saiu da barra lateral; YouTube Music mostra estado da conta, conectar/desconectar e as playlists sincronizadas.
- Cards de fonte: visual neutro (sem cor por fonte; a selecionada ganha o destaque verde do app), area de imagem 16:9 em cada card com selo de status (Neste computador, Conectado, Desconectado, Todas as fontes) e abaixo nome, contagem e descricao. As imagens sao `public/sources/local.svg`, `youtube.svg` e `favorites.svg`: trocar o arquivo (mesmo nome) troca a arte; se a imagem falhar, o card mostra so o fundo em degrade.
- Cards de playlist (`PlaylistCard`): mosaico de ate 4 capas (ou inicial), nome em ate 2 linhas, meta e aviso; ao passar o mouse ou focar aparecem Aleatorio e Tocar (sempre visiveis em telas de toque); selo `Tocando` na playlist da fila; botao de Tocar vira spinner enquanto a playlist e preparada. Tocar pelo card nao sai da tela Fontes: a playlist vira a selecionada, uma playlist online e carregada inteira antes (a fila precisa de todas as paginas), faixas indisponiveis sao puladas e, sem faixa tocavel, aparece um aviso.
- Sincronizacao: indicador no cabecalho (`SyncIndicator`) mostra o estado das contas (Sem conta conectada, Conectando, Sincronizando N, Playlist incompleta, Erro, Sincronizado). O painel lista cada servico com Conectar/Atualizar lista e as playlists carregando (com barra de progresso quando o total e conhecido), na fila, incompletas ou com erro e "Tentar de novo". Os cards de playlist do YouTube mostram o mesmo progresso e o erro, e a tela da playlist mostra o erro com "Tentar novamente".
- Preparo em segundo plano: o painel de sincronizacao mostra "N de M playlists prontas para tocar", o progresso da passada ("Preparando playlists 2 de 5", ou "Preparo interrompido" com o motivo) e o interruptor "Preparar playlists em segundo plano" (salvo no navegador). A tela do YouTube Music mostra quantas playlists estao prontas.
- Playlists de episodios (`VLSE`, "Episodios para mais tarde"): o parser le tambem `musicMultiRowListItemRenderer` (melhor esforco, sem esquema publicado) e uma resposta sem nenhuma linha vira playlist vazia (sem erro, com o card "Playlist vazia"). Se houver linhas que nao foram lidas, o log registra so as contagens por tipo de linha (`songs`, `episodes`), nunca ids ou textos.
- Aba `Roteiros` do drawer de logs (antes `Player`): cada roteiro é uma seção colapsável, fechada por padrão; executar abre a seção. Roteiros: `Roteiro do player` (qualquer playlist) e `Roteiro local` (só playlist 100% local; limites mais apertados: início > 0,8 s e silêncio entre faixas > 0,7 s dão atenção; passo final `Trocar para outra biblioteca`, que toca a primeira faixa de outra biblioteca local e confere que a fila foi substituída; sem outra biblioteca o passo é pulado). Um roteiro por vez. Detalhe do roteiro do player:
Roteiro de testes do player (modo desenvolvedor, drawer de logs, aba `Player`): toca de verdade a playlist aberta (4+ faixas tocaveis) e mede primeira faixa, proxima com tempo e em toques seguidos, anterior, pausa/retomada, seek, troca automatica no fim, repetir faixa e aleatorio. Passo a passo com OK/Atencao/Falhou, tempos e nota; "Copiar relatorio"; cada passo tambem vai para o log como `player test: step=...`. So le e toca; ao fim deixa o player pausado e a repeticao desligada.

## Celular (Android), até 760 px

Feito em `src/mobile.css` (carregado por último) e pequenos ajustes no `App.vue`; acima de 760 px nada muda. Menu lateral vira gaveta modal (`role="dialog"`, `aria-modal`, `inert` quando fechada, fecha ao escolher qualquer item, abre sempre no topo, Configurações e Logs fixos no rodapé da gaveta). Barra superior só com ícones de 44 px (menu, busca, sincronização, conta); o painel de sincronização ocupa a largura da tela. Player em duas linhas (faixa e favorito em cima; anterior, play, próxima e progresso embaixo; volume oculto; repetir e fila ao lado dos controles), com `aria-valuetext` no progresso. Lista de faixas sem origem e duração; o título da playlist não se repete sob o hero; cards de Fontes com arte mais baixa; textos "este dispositivo" em vez de "este computador". Visualizador entre a barra e o player, com botão de fechar. Configurações em diálogo com seções roláveis. Margens do sistema (barra de status, recorte e teclado) vêm do `MainActivity.kt`, não do CSS. Toques de 44 px, anel de foco visível, contraste maior nos textos secundários e transição da gaveta desligada com `prefers-reduced-motion`. Pendente: botão voltar do Android para fechar gaveta e diálogos, tema claro, tela de logs e fluxos de importação local (seletor de arquivos do Android) em 375 px.


## Downloads por playlist (D-019)

- **Botão de download** ao lado da engrenagem da playlist (`PlaylistDownloadButton`): ícone de seta para baixo, contornado quando inativo e preenchido na cor de destaque quando ativo (`aria-pressed`). O rótulo informa o progresso ("Baixando: 3 de 12"). Não aparece em playlists só locais nem nos favoritos locais.
- **Ligar** manda a lista de ids do YouTube da playlist ao worker; **desligar** pede confirmação quando há faixas salvas e apaga o que só essa playlist segurava. A escolha pertence ao worker (guardada no índice do cache), não à interface: a interface só liga/desliga e espelha o estado. O worker lê a lista de faixas do catálogo de playlists; ao iniciar, as playlists ligadas com listagem velha (mais de 6 h) são relidas em segundo plano, uma a uma, pelo orquestrador (não em rede celular nem com economia de dados).
- **Selo na faixa**: ao lado do título, `CircleCheck` para "Baixada neste dispositivo" e `LoaderCircle` pulsando para "Baixando" (sem animação com `prefers-reduced-motion`). Faixas locais nunca recebem selo.
- **Estado** vem do worker (`get_track_cache_snapshot` e o evento `track-cache`); `play` e o seek chamam `signalPlayerBusy`, que pausa os downloads por alguns segundos.
- Pendente: menu de contexto com "Propriedades" e o gestor de armazenamento.

## Estado da rede (D-020)

- **Selo na barra superior** (`ConnectivityBadge`, ao lado do indicador de sincronização): aparece só quando algo está errado. "Sem rede" (ícone de Wi-Fi cortado) ou "YouTube indisponível" (nuvem cortada). É uma região `role="status"` sempre presente, para a mudança ser anunciada. No celular fica só o ícone (44 px), com o texto no `title` e para leitores de tela.
- Os eventos `online`/`offline` do navegador só pedem uma sonda ao app (`check_connectivity`); o veredito é do monitor nativo.

## Sem conexão: só o que está baixado toca (D-020)

- Offline (ou com o YouTube indisponível), as faixas do YouTube **não baixadas** ficam bloqueadas na lista: esmaecidas, `aria-disabled`, selo "Sem rede" e a explicação no `title`. As baixadas e as locais continuam normais.
- Próxima/anterior e o fim da faixa **pulam** as bloqueadas; se nenhuma sobrar, aparece "Sem conexão: não há outra música baixada na fila." Clicar numa bloqueada mostra o motivo e pede ao monitor que reconfira a rede.
- Ao ligar o download de uma playlist sem espaço suficiente em disco (deixando 1 GB livre), o botão não liga e um aviso diz de quanto precisa e quanto há livre.

## Visualizador em tela cheia e preferências de reprodução (2026-11-27)

- O visualizador da gaveta ocupa a linha do meio, dentro do padding, e é recortado nela. Antes cobria a gaveta inteira, então as barras subiam sobre o cabeçalho e iam até a borda da janela. A área vai até 20 px da borda da janela.
- A frase "Reagindo ao áudio em reprodução" saiu. Quando pausado, continua "Dê play para ativar o movimento".
- Volume, mudo, modo de repetição e a última playlist aberta são guardados nas configurações do usuário (`vibedeck:user-settings`). O volume salvo vai ao backend antes de a tela ler o estado dele: o backend começa em 100% e isso sobrescrevia a preferência. Ao abrir o app, a última playlist aberta volta se estiver na tela inicial.
- Não validado na tela ainda: a altura e a largura das barras em janela pequena e em modo claro, e a volta à playlist depois de reiniciar.

- Capas em alta (2026-11-27): a visualização grande tenta primeiro a maior capa do YouTube (`maxresdefault`, depois `sddefault` e `hqdefault`) e, nas capas do Google, pede `=w800-h800`. Uma imagem com menos de 200 px de largura é tratada como o placeholder cinza do YouTube e troca pela próxima. Regras em `src/services/cover-art.ts`.
- A capa do player fica dentro do quadrado da miniatura (`.mini-cover`), e não mais numa imagem solta por cima da barra. Com capa, o fundo do quadrado é o verde padrão do app (`#b9f36b`).
- Capa grande (2026-11-27): a inclinação e o brilho seguem o ponteiro em toda a janela da visualização, não só sobre o card, e o brilho do vidro ficou mais forte. Medido contra a janela inteira; o teste de direção foi ajustado para isso.
- Capa grande, transição (2026-11-27): a capa que a faixa já tem aparece de imediato; a maior versão é pré-carregada em segundo plano e trocada só quando é uma imagem real (não o placeholder). Os endereços já carregados ficam em memória durante a sessão.
- Visualizador de fundo da playlist (2026-11-27): ocupa toda a área ao lado da sidebar, entre a barra superior (72 px) e o player (92 px). Antes era limitado à coluna central de 1080 px.
- Barras do visualizador (2026-11-27): margem lateral mínima de 16 px (2,5% da largura) em cada lado, para que a primeira e a última barra não encostem nas bordas da área.
- Fila (2026-11-27): ao abrir, a fila rola até a faixa que está tocando e segue a troca de faixa enquanto está aberta. A marcação usa o estado do backend (snapshot) quando a reprodução é nativa, porque a faixa da tela pode ficar atrás durante a transição.

- Visualizador e volume (2026-11-27): os níveis do espectro descrevem a música, não a saída, então 20% e 100% de volume desenham as mesmas barras para a mesma faixa. O backend analisa o áudio antes do volume, e a tela não aplica mais ganho de compensação pelo volume.
- Reatividade do mascote (2026-11-27): leitura do visualizador a 16 ms (era 33 ms); batida medida contra a média recente do baixo (~150 ms), e não contra a amostra anterior, então o baixo sustentado não vira batida; liberação da batida em 150 ms; escala do mascote 0,22 (era 0,14), raio das órbitas +70% (era +45%), e a energia acelera as órbitas. Testes de resposta do mascote continuam passando.

## Adaptações para Android TV e Android (proposta, 2026-11-27)

Estado: **proposta para revisão**, nada disto está implementado. Alvos: desktop Windows, Android (celular) e Android TV (Google TV), com a mesma base de código.

### Princípios

- **Foco é o cursor da TV.** Todo elemento interativo recebe foco por direcional, mostra um contorno visível e segue a ordem visual da tela (esquerda para direita, cima para baixo).
- **Nada depende de hover ou arrasto sem alternativa.** O que hoje só funciona com mouse ganha um equivalente por teclado/controle.
- **Distância de leitura.** Na TV o texto e os alvos são maiores e o contraste sobe; o conteúdo não encosta nas bordas.
- **Três modos, não um caso do celular.** Desktop, celular (até 760 px, `mobile.css`) e TV (layout próprio, ativado por Leanback ou por tamanho de tela de 10 pés).

### Tela a tela

| Tela / área | Hoje (desktop) | Na TV e no Android | Ponto a decidir |
|---|---|---|---|
| Sidebar (navegação, favoritos, bibliotecas, YouTube Music) | Lateral fixa, com scroll | Na TV: faixa à esquerda que recebe foco, abre em foco, fecha com voltar. No celular: gaveta (já existe) | Quanto da sidebar aparece sem foco |
| Barra superior (busca, configurações, conta) | Fixa no topo | Na TV: a busca abre um teclado na tela; configurações e conta viram itens focáveis | Teclado de TV ou ditado por voz |
| Lista de faixas | Linhas com hover e coração | Foco em linha, OK toca, menu (botão de opções) abre favorito/fila. Sem hover | Quantas linhas por tela (espaço vertical) |
| Player (barra inferior) | Controles com mouse e arrasto na barra | Play/pausa, anterior e próxima com foco; a barra de progresso anda com esquerda/direita em passos de 10 s | Passo do avanço |
| Fila (painel) | Painel lateral | Painel que ocupa a altura da tela, foco na faixa atual ao abrir (já é assim) | Largura em TV |
| Capa em tela cheia | Inclinação e brilho seguem o ponteiro | Sem inclinação: capa centralizada, OK/voltar fecham. O brilho pode ficar parado | Animação de abertura |
| Visualizador em tela cheia | Cobre a gaveta, com controles de desenvolvedor | Sem controles de ajuste; só os visualizadores, com controles em uma aba de configurações | Quais visualizadores valem em TV |
| Configurações | Abas laterais | Abas no topo, foco entre seções, itens em lista | Quantas seções por tela |
| Biblioteca local e YouTube | Cartões e listas com scroll | Grades com foco; cartões maiores | Número de colunas |

### Medidas técnicas

- **Margem de segurança (overscan):** conteúdo fora de uma área de cerca de 5% nas bordas (3% no topo e no fundo, quando a TV corta).
- **Tamanho mínimo de alvo:** 48 px de altura para qualquer item focável na TV (o celular já usa 44 px).
- **Foco:** contorno de 3 px com contraste de pelo menos 3:1 contra o fundo, em todos os temas.
- **Visualizadores:** medir o desempenho num chip de TV antes de liberar o mascote e o espectro em tela cheia (mesma medição do Moto G35: CPU por thread e RAM do processo e do renderizador).

### Ordem de trabalho sugerida

1. Foco e ordem de navegação nas telas principais, testados no emulador de celular com `adb shell input keyevent`.
2. Layout de TV (margem, tamanhos, sidebar com foco) num emulador de Android TV.
3. Desempenho dos visualizadores no chip da TV física.
4. Ajustes finos de design com a TV em mãos.

### Perguntas em aberto

- Busca na TV: teclado na tela, ditado por voz, ou só navegar pela biblioteca?
- O visualizador de espectro e o mascote devem existir em TV, ou só em celular e desktop?
- O controle remoto deve ter atalhos próprios (por exemplo, botão de canal para próxima faixa)?
- Cabeçalho no menu lateral, só TV (2026-11-27): no layout de TV (`html.tv-layout`, detectado pelo user agent do Android TV ou pela chave de teste `vibedeck:layout-mode` = `tv`), a barra com busca, configurações, sincronização, conexão e conta vai para o topo do menu lateral (teleport para `.sidebar-header-slot`). Desktop e celular mantêm o cabeçalho acima da página.

## Estilos por ambiente (2026-11-27)

- `src/styles/shared/tokens.css`: fontes e a escala de `z-index` (`--z-*`). Igual em todos os designs.
- `src/styles/shared/components.css`: a aparência dos componentes (cores, bordas, tipografia, estados), igual em desktop, celular e TV.
- `src/styles/desktop.css`: só a geometria do desktop (onde ficam sidebar, conteúdo, barra superior, player, visualizador e fila), escopada em `:where(html:not(.layout-mobile):not(.tv-layout))`.
- `src/styles/mobile.css`: a geometria do celular, sob `html.layout-mobile`. Começa com a própria cópia da geometria-base e depois os ajustes do celular. A classe é posta pelo app quando a janela é estreita (até 760 px, no modo automático) ou quando Layout de tela força Celular.
- `src/styles/tv.css`: a geometria da TV, sob `html.tv-layout`, no mesmo formato (base própria, depois os ajustes).
- Ordem em `src/main.ts`: tokens → components → desktop → mobile → tv.
- O escopo usa `:where()`, que não soma especificidade: a cascata ficou igual à de antes da separação, mas mudar a geometria de um ambiente não afeta os outros.
- Regra para mudanças: aparência que vale para todos vai em `shared/components.css`; posição, tamanho e grade vão no arquivo do ambiente.

## Navegação por controle na TV (2026-11-27)

- Três zonas, da esquerda para a direita: **menu** (trilho lateral) → **conteúdo** → **player** (tela que entra pela direita). Diálogos (configurações, biblioteca, capa, logs) são uma zona fechada, de onde as setas não saem.
- As setas andam só dentro da zona atual, pelo item mais próximo na direção. Na borda, passam para a zona vizinha e caem no último item focado nela (ou no item ativo do menu, ou no mais próximo).
- Linhas de lista (`data-tv-row`) são um grupo: Esquerda/Direita percorrem os controles da linha; Cima/Baixo vão para a linha vizinha.
- Conteúdo → Direita na borda abre o player (foco no play). Player → Esquerda na borda fecha e volta ao item de antes. Voltar fecha o que estiver aberto e, no Início, sai do app.
- Tela do player: capa, título e autor no alto à esquerda (como o visualizador do desktop), visualizador ao fundo, controles embaixo. A fila fica recuada na borda direita e desliza para dentro quando o foco chega nela, entrando na faixa que está tocando.
- Simular o controle: no desktop, setas, Enter e Backspace (Voltar), com Layout de tela em TV; na TV, `scripts/tv-remote.ps1`.
- Menu da TV em três grupos, na ordem de uso: navegação (busca, Início, Fontes) no topo, biblioteca (playlists) no meio, sistema (sincronização, conta, configurações, logs) embaixo. O botão ☰ não aparece na TV (o menu abre quando o foco entra). Playlists mostram a capa da primeira faixa (ou uma letra); a da fila tem anel verde e, tocando, o equalizador. Seções longas mostram 6 playlists e "Ver todas", que leva a Fontes. Com o menu aberto, o conteúdo fica em 45% de opacidade.
- Modo só visualizador da tela do player: 15 s sem entrada fazem os controles sumirem (fade) e a fila sair toda pela direita; ficam o visualizador, a capa e o título. A primeira entrada depois disso (tecla, toque, clique ou o Voltar do controle) só traz tudo de volta e não age; as seguintes funcionam normalmente. Movimento do mouse também acorda, sem ser descartado.
- Configurações e logs pelo controle (TV): ao abrir as configurações, o foco vai para a seção atual; Cima/Baixo passam pelas seções, Direita entra nas opções, e Voltar fecha e devolve o foco ao botão que abriu. Nos logs, a primeira seta entra no painel (que foca o próprio contêiner ao abrir); na lista de eventos, Cima/Baixo rolam a lista até a ponta e só então o foco segue. Na TV, as configurações aparecem ampliadas (zoom 1,35) e todo controle desses painéis mostra contorno branco no foco.

## Início (2026-11-27)

- É a tela de abertura do app. No alto, um destaque que muda com o estado: **Tocando agora/Pausado** (capa nítida, título, artista e de onde toca; Pausar/Tocar e Abrir o player na TV, Abrir playlist no desktop), **Continuar ouvindo** (a última playlist aberta; Tocar e Abrir playlist) ou **boas-vindas** (saudação pela hora; Ir para Fontes e Conectar).
- Abaixo, fileiras horizontais de cards. **Suas playlists** vem primeiro, com as tocadas mais recentemente na frente (ordem guardada só neste aparelho) e a da fila marcada com anel verde e equalizador. Depois vêm as fileiras da home do YouTube Music, com os títulos que o serviço dá (Ouvir de novo, Mixes, Álbuns, Lançamentos...).
- Feed do YouTube Music: o comando `load_youtube_home` (`youtube_home.rs`) pede `FEmusic_home` com a sessão da conta, mais até 2 continuações, e guarda até 10 fileiras de 20 itens em `youtube-home.json`. O cache vale 3 horas: a Início mostra o salvo na hora e só busca de novo quando ele passou disso (ou pelo botão Atualizar). Sem rede, fica o salvo; se a busca falha, mostra o salvo marcado como "Recomendações salvas". Sem conta, um aviso com Conectar no lugar das fileiras.
- O parser só aceita o que entende: cards com lista viram playlist (`VL…`) ou álbum (lista `OLAK5uy_` do botão de play); cards e linhas de música viram música; artistas e itens sem id são descartados.
- Abrir: playlist da biblioteca abre como sempre. Lista que não está na biblioteca (mix, álbum, playlist da comunidade) abre como lista temporária `home:<id>`, carregada pelo mesmo comando das playlists (até 9 páginas); faixas de álbum herdam capa e artista do card. Música toca na hora, com as outras músicas da fileira na fila. Ficam guardadas só a lista aberta e a que a fila está tocando; elas não aparecem na lateral nem têm download ou configuração.
- No YouTube Music, um card de música toca a faixa seguida de um rádio (`RDAMVM…`); aqui, por enquanto, a fila é a própria fileira. O rádio precisa do endpoint `next` do serviço (não é uma página de playlist); a inserção na fila sem reiniciar a música já existe (menu de contexto, abaixo).
- Na TV, os cards ficam maiores (200 px) e crescem no foco; as setas andam pelos cards pela posição na tela (Esquerda/Direita na fileira, Cima/Baixo entre fileiras e o destaque).

## Menu de contexto e "Tocar a seguir" (2026-11-27)

- Abre com clique direito (desktop), toque longo (celular) e OK segurado por meio segundo (controle da TV; OK curto age como antes). Vale para as playlists da lateral, as faixas de uma playlist e os cards da Início. Componente `ContextMenu.vue`: setas andam pelos itens, Enter escolhe, Esc/Voltar ou clique fora fecham, e o foco volta ao item que abriu. Na TV aparece como painel à direita, com itens grandes.
- Itens: Tocar, Tocar em aleatório (listas), **Tocar a seguir**, **Adicionar ao fim da fila**, Adicionar/Remover dos favoritos (músicas), Abrir (listas), Configurar playlist, Renomear e Excluir (bibliotecas locais), Abrir no YouTube Music (fora do Android).
- Tocar a seguir põe as faixas logo depois da que está tocando; vários seguidos entram em ordem, um depois do outro. Adicionar ao fim põe no fim. Uma faixa que já está na fila muda de lugar em vez de repetir, e a que está tocando nunca sai do lugar (`services/queue-edit.ts`). Uma playlist online é carregada inteira antes. Sem nada tocando, as faixas simplesmente começam a tocar.
- A fila editada vai para o player nativo pelo mesmo comando da troca de repetição (`set_audio_repeat_mode`, numa nova geração da fila): a música continua sem cortar, e a próxima faixa (botão, fim da música ou controles de mídia do Android) já é a inserida. Na fila, as faixas de "Tocar a seguir" levam a etiqueta "A seguir" até tocarem.
- **Adicionar à playlist** (com a conta conectada): abre um segundo menu só com as playlists do YouTube Music que são suas. Vale para uma música e para uma lista inteira (vão todas as músicas do YouTube dela; locais ficam de fora, porque uma playlist do YouTube só aceita vídeos do YouTube). O comando `add_to_youtube_playlist` manda tudo em lotes de 100 numa só edição da playlist. O serviço **não** pula repetidas (`DEDUPE_OPTION_SKIP` pula a verificação), então o app confere antes: com repetidas, pergunta se adiciona de novo, só as novas ou nada (o foco começa na opção segura). A mesma música duas vezes aparece como duas linhas: elas se distinguem pelo `entryId` (o `playlistSetVideoId`), usado na leitura da página, na paginação, no catálogo salvo e na remoção. Depois, a playlist é recarregada para as novas faixas aparecerem aqui.
- **Remover desta playlist** (item em vermelho): só nas faixas do YouTube dentro de uma playlist sua. A remoção precisa do id da entrada na playlist (`playlistSetVideoId`), que o app não guarda junto da faixa; o comando `remove_from_youtube_playlist` lê as páginas da playlist até achar a música (até 40 páginas), remove a primeira ocorrência e a playlist é recarregada.
- **Playlists suas:** o YouTube só oferece editar/excluir no menu das playlists do dono (`playlistEditorEndpoint`/`deletePlaylistEndpoint`); as salvas de outras pessoas oferecem "salvar na biblioteca", e "Músicas que gostei" nenhum dos dois. Daí sai o campo `owned` de cada playlist da biblioteca (`is_owned_card`). Marca: ícone de pessoa na lateral (desktop), "Sua ·" antes da contagem na TV, nos cards de Fontes e da Início, e a dica "Playlist sua: aceita músicas novas". O campo chega com a lista de playlists de cada abertura do app (offline, só depois da primeira sincronização).
- Limite conhecido: trocar o modo de repetição pode remontar a fila a partir da playlist de origem e tirar as faixas inseridas.
- Testar na TV: `scripts/tv-remote.ps1 hold` faz o OK segurado.

## Busca (2026-11-27)

- Digitar na caixa de busca abre a tela de resultados (em qualquer tela menos numa playlist). **Na sua biblioteca** atualiza a cada letra, offline: playlists cujo nome bate e músicas de tudo o que já foi carregado (título primeiro, depois artista/álbum; sem diferença de maiúsculas e acentos; todas as palavras precisam aparecer; cada música uma vez). O YouTube Music é buscado no Enter ou depois de 0,6 s sem digitar.
- Seções do YouTube: **Melhor resultado** (quando é música, álbum ou playlist; artista ainda não, porque não há página de artista), **Músicas** (lista; mostra 6 e "Ver mais" busca mais pelo filtro da seção), **Álbuns** e **Playlists** (fileiras de cards). Tudo usa o menu de contexto e abre como as listas da Início; tocar uma música enfileira as outras da seção.
- Backend `search_youtube_sections` (`youtube_search.rs`): uma busca sem filtro (melhor resultado, álbuns, playlists) e uma com o filtro de músicas (a sem filtro traz poucas). O serviço já mostrou os resultados de dois jeitos e o parser aceita os dois: estantes com título ou, como hoje, uma lista única misturando tudo, agrupada aqui por tipo; os chips de filtro do topo dão o "Ver mais" de cada grupo (`search_youtube_more`). Os campos da segunda linha são separados só pelo " • ", porque vários artistas vêm como partes do mesmo campo ("Starley", " e ", "Ryan Riback").
- Numa playlist, a caixa continua filtrando a playlist e aparece "Buscar “X” em tudo"; Enter também leva para a busca completa. Apagar o texto volta para a tela de antes. Na TV, Voltar numa lista aberta pelos resultados volta para eles (sem buscar de novo); Voltar nos resultados vai para a Início.
- A antiga playlist temporária "Busca: X" saiu. O comando antigo `search_youtube_music` não é mais usado pela interface.

## Playlist e player vazio na TV (2026-11-27)

- **Cabeçalho em uma linha** na playlist (`.hero-tracks`): nome, quantidade de faixas e ações; sem o rótulo, o título repetido e a decoração. A lista ocupa o resto da tela (6 faixas inteiras em 960×540).
- **Player sem música não abre** (todos os controles ficam desabilitados e o foco do controle não teria para onde ir): mostra o aviso para abrir uma playlist. Se a faixa sumir com o player aberto, a seta para a esquerda sempre sai dele.

## Tela do player na TV: caixa da faixa, título e repetição (2026-11-27)

- Capa, título, artista e controles dividem a mesma caixa: recuo `--tv-player-inset` (96 px) e largura máxima de 920 px.
- O título fica em **uma linha** (`components/MarqueeText.vue`): se não couber, desliza devagar (32 px/s) até o fim e volta, parando nas duas pontas. Anima só `transform`, pausa com o player fechado e vira reticências com movimento reduzido. O artista usa reticências.
- O botão de repetição é movido (`Teleport`) para a linha de controles do player (`.repeat-slot`), então entra, sai e some junto com ela. No desktop e no celular ele continua no lugar de antes.

## Gestos no celular (2026-11-27)

Valem no layout de celular com a janela estreita (até 760 px), onde o menu é uma gaveta. A regra fica em `services/gestures.ts`.

- **Quatro lugares lado a lado:** menu ↔ seção (Início, Fontes ou Busca) ↔ playlist (a última aberta, ou a que toca) ↔ **fila**. O que não existe é pulado e fica apagado no **indicador**, que fica **abaixo do player** (num espaço reservado) e aceita toque.
- **Fila no celular** é uma tela, não um botão flutuante: ocupa a área acima do player. No player expandido, uma marca discreta na borda direita avisa que um arrasto lateral (qualquer sentido) ou um toque abre a fila.
- **Carrossel** (`services/carousel.ts`): o conteúdo acompanha o dedo e desliza para dar lugar ao próximo (o cabeçalho e o visualizador ficam parados). Passa de lugar com um movimento rápido ou arrastando 30% da largura; sem destino, resiste e volta. Só `transform`, direto nos elementos, sem passar pelo Vue; sem animação com movimento reduzido.
- O player expandido carrega a **capa em resolução maior**, como a TV.
- **A fila é uma camada sobre a página**, que continua montada embaixo: entre ela e a página, as duas se movem **lado a lado**. Devolver a página ao lugar no meio do movimento faz ela piscar (foi um defeito: a playlist reaparecia antes de a fila entrar e entrava de novo na saída).
- **Player seguindo o dedo:** puxar para cima traz o expandido de baixo; empurrar para baixo o leva embora. Passa com um movimento rápido ou 22% da altura; senão volta. No player expandido, a fila entra e sai pela direita.
- **Player:** arrastar para cima (ou tocar nele) abre o **expandido**, com capa grande, controles, fila e o visualizador ao fundo; arrastar para baixo, o puxador no topo ou o voltar fecham. É o mesmo player da barra (`styles/mobile-player.css`), no lugar da antiga gaveta do visualizador no celular.
- **Não são gestos:** arrasto que começa em controle deslizante ou em linha que rola para o lado, com algo aberto por cima, lento (mais de 0,7 s) ou na diagonal.
- Não usar a borda da tela para gesto: no Android ela é o voltar do sistema.

- **Só visualizador:** no player expandido, **dois toques rápidos** fora dos botões entram e saem. Ficam o visualizador (mais forte), a capa, o título e o artista; um aviso no canto ensina a sair, fica nítido por 3,5 s e depois discreto (um toque o destaca). Ali o arrasto lateral não abre a fila; arrastar para baixo continua fechando o player, e o voltar sai primeiro do modo.

## Carrossel de capas, barras de rolagem e playlists (2026-11-28)

- **Carrossel:** no player expandido do celular, as capas anterior e próxima aparecem nas laterais. São as mesmas faixas que os botões tocariam, e a versão nítida delas carrega antes. Arrastar a capa (ou tocar numa lateral) troca de música; arrastar fora dela continua abrindo a fila. Sem vizinha, o arrasto resiste. No modo só visualizador as laterais somem.
- **Barras de rolagem:** só em `styles/shared/scrollbars.css`. Não use `scrollbar-width` nem `scrollbar-color`: com elas o Chromium ignora o estilo do app. No layout Celular a barra vertical é fina e as fileiras da Início não têm barra.
- **Criar e excluir playlist (YouTube Music):** "+ Nova playlist" em Fontes e "Nova playlist…" dentro de "Adicionar à playlist" (já com as músicas). A playlist nasce **privada**. "Excluir" existe só nas playlists do usuário (cartão em Fontes e menu de contexto), pede confirmação e abre com o foco em Cancelar.

## Volume por modo (2026-11-28)

- **Escolha e saída são separadas.** O volume e o mudo escolhidos no layout Desktop são a preferência; o que sai depende da política.
- **Política fixa (100%, sem mudo):** sempre que o controle de volume não aparece (layouts TV e Celular, inclusive Auto com janela estreita, e Android). A interface avisa com `set_volume_policy`; no Android o backend é fixo por conta própria.
- O player nativo aplica a política e o estado dele devolve a **preferência**, nunca o 100% forçado. Ao voltar ao Desktop, o volume anterior vale de novo. O `<audio>` da página segue a mesma regra.

## Artistas (2026-11-28)

- **Busca:** o YouTube Music traz uma seção **Artistas** (fotos redondas), com uma busca própria de artistas depois das músicas; o melhor resultado também pode ser um artista.
- **Página do artista:** foto, ouvintes, Tocar e Aleatório (todas as músicas quando há essa lista), as principais músicas, "Ver todas", as fileiras do serviço (álbuns, singles, vídeos, playlists, artistas parecidos) e "Sobre". "Voltar" refaz o caminho entre artistas e depois volta à tela de origem; de um álbum aberto ali, volta ao artista.
- **Menu da música → "Ir para o artista":** usa os artistas ligados àquele vídeo (`youtube_track_artists`), não uma busca por nome; com mais de um, pergunta qual. Sem ligação (envio simples ou arquivo local), abre a busca pelo nome.

## Faixa tocando em listas (2026-11-28)

- **Uma linha só** por lista mostra "tocando" (barras, faixa lateral e fundo): a entrada que está tocando (`entryId`, preservado pelo player nativo); em outra lista, a primeira com a mesma faixa ou o mesmo título e artista (`playingRowIndex`).
- As **outras linhas da mesma música** só têm o título em verde. Na fila vale o mesmo, pela posição do player.

## Ícones, banner e abertura no Android (2026-11-28)

- **Artes de origem:** `src-tauri/icons/android-source/` (frente transparente, fundo e banner). Para refazer os PNGs: `.scriptsandroid-icons.ps1` (símbolo a 70%; o fundo é achatado sobre `#0B0D12`).
- **Vetores** (editados direto em `res/drawable`): `ic_launcher_monochrome` (tema do Android 13+) e `ic_notification` (versão simplificada: duas órbitas e três bolinhas; só na notificação de música).
- **Abertura:** Android 12+ mostra o ícone sobre `#0B0D12`; antes disso, só o fundo escuro. O desktop continua com o ícone anterior.

## Botão voltar no Android (2026-11-27)

O `MainActivity` pergunta à página (`window.__vibedeckBack`) antes de sair do app, no celular e na TV. Ela fecha uma coisa por vez, a de cima primeiro (menu de contexto, janela das Fontes, fila, configurações, logs, visualizador, capa, player da TV, menu lateral), depois volta para a Início. Só na Início, sem nada aberto, o app é fechado. **Janela ou painel novo precisa entrar nessa lista** (`registerTvBack` no App.vue).

## Janela de celular no desktop (ferramenta de desenvolvimento, 2026-11-27)

- Num build de **debug no desktop**, escolher o layout **Celular** em Configurações → Geral deixa a janela com formato de telefone (390 × 844, ou a altura que couber na tela), redimensionável de 360 a **760 px** de largura (onde terminam os estilos de celular). A janela normal não passa de 960 px para baixo (`tauri.conf.json`).
- Ao sair do layout Celular, voltam o tamanho, os limites e o estado maximizado de antes. O layout **Automático** não mexe na janela.

## Simular toque (ferramenta de desenvolvimento, 2026-11-27)

Três perguntas separadas: **onde roda** (`isAndroidDevice()`), **que layout mostra** (a opção de layout) e **se o toque é simulado**. A simulação não muda as outras duas e não finge ser Android.

Liga só quando as quatro valem: build de **debug no Windows** (no release o código nativo não existe), **fora do Android**, layout **Celular escolhido à mão** (no automático não liga) e a opção **Configurações → Desenvolvedor → Simular toque** marcada (desligada por padrão).

- Reproduz: CSS `hover: none` e `pointer: coarse`, eventos de toque, tocar, segurar (menu de contexto) e arrastar para rolar.
- Não reproduz: tamanho e imprecisão do dedo, vários dedos, teclado virtual, bordas da tela, botão voltar, recursos do Android nem o desempenho. `ontouchstart` em `window` só aparece depois de recarregar.
- Para telas que dependem de hover, perguntar pela capacidade (`@media (hover: none)`), não pelo aparelho.

## Equalizador e ganho (2026-11-27)

- Configurações → **Áudio**: ganho (−12 a +12 dB, vale também com o equalizador desligado), equalizador de 10 faixas (31 Hz a 16 kHz, ±12 dB), predefinições e restaurar. Guardado no aparelho (`vibedeck:audio-settings`).
- Aplicado no motor nativo (`src-tauri/src/audio/equalizer.rs`), entre a leitura do visualizador e o volume: as barras continuam descrevendo a música original.
- Desligado (ou plano) e com ganho em 0 dB, as amostras passam intactas e sem custo; só as faixas alteradas são calculadas.
- Reforços que passariam do limite são suavizados perto do topo, em vez de cortados.
- No controle da TV: cima e baixo mudam de linha; esquerda e direita ajustam.

## Anel de foco (2026-11-27)

- **Um só anel**, para controle e teclado, em `src/styles/shared/focus.css`: duas **meias-luas**, **verde** em cima e à esquerda e **branca** embaixo e à direita, que afinam nos cantos **sem se encostar**. As cores guardam a memória da época em que o app tinha dois anéis; as pontas abertas surgiram como falha durante a construção e viraram parte do desenho.
- São duas sombras deslocadas em sentidos opostos, sem expansão. O formato vem dos cantos arredondados: elemento sem canto próprio recebe um nesse arquivo.
- Componente novo **não** define `outline` ou sombra própria para foco. Linhas de caixas com rolagem entram na lista do anel interno.
- Ao receber o foco, as meias-luas **se abrem** a partir do elemento em 0,16 s (só na entrada; sem movimento quando o sistema pede movimento reduzido). Anima-se apenas `--focus-open`, para não apagar as transições de cada componente.
- Mais grosso na TV; no tema claro, a metade branca vira escura. O realce de passar o mouse não é o anel e não mudou.

## Desempenho na TV (2026-11-27)

- Medido numa TV TCL (armv7, 2 GB, WebView a 960×540 com DPR 2) na playlist de 632 faixas, tocando: de **10,7 FPS** (quadro típico de 100 ms, picos de 250 ms) para **47 FPS** (16,7 ms típico, 34 ms no p95).
- **Causa 1 — App inteiro re-renderizando:** os níveis do visualizador (a cada 16 ms) e a posição da música (a cada 250 ms) eram `ref`s usados no template do App.vue, então cada atualização refazia o template todo (inclusive centenas de linhas de faixas): 68% do JS. Agora chegam por um "canal" que só quem desenha lê (`visualizers/levels-feed.ts`: `:feed` no visualizador, `PlayerProgress.vue` para a barra e os tempos). Regra: valor que muda várias vezes por segundo não entra no template do App.
- **Causa 2 — variável CSS em `<html>`:** mudar um custom property no elemento raiz faz o navegador recalcular o estilo da página inteira (~340 ms por vez na TV). O anel de progresso da aba "Tocando" agora recebe `--progress` no próprio elemento. Regra: nada que muda com frequência em `document.documentElement.style`; trocas de classe no `<html>` (abrir o player, modo ocioso) custam um recálculo cada, aceitável só por serem raras.
- **Animações contínuas:** só `transform` e `opacity` (animar `height` ou `box-shadow` repinta a cada quadro). Mesmo assim, barras animadas dentro do menu que rola derrubavam a Início de 59 para 30 FPS: na miniatura da playlist elas são paradas. Medir na TV antes de criar outra animação contínua.
- **Foco do controle:** o brilho da borda mede todos os alvos, então só é calculado quando o foco para (150 ms), e é aplicado direto nos dois elementos (`data-hint`), sem passar pelo template do App.
- Como medir: `adb forward tcp:9333 localabstract:webview_devtools_remote_<pid>` e usar o DevTools (ou CDP) no WebView da TV; `top -H` no aparelho mostra a thread `CrRendererMain` (o JS e o estilo). A build é a de debug (o Rust sem otimização pesa no áudio, não na interface).
- Próximo ganho possível: desenhar o visualizador a 30 FPS na TV.

## Listas longas: `VirtualList` (2026-11-27)

Toda lista que pode passar de algumas dezenas de itens usa `components/VirtualList.vue` (a conta fica em `services/virtual-window.ts`, sem DOM). Hoje: faixas da playlist e fila do player.

```vue
<VirtualList ref="list" :items="tracks" :item-key="trackKey" :estimated-height="64" :keep="[currentIndex]">
  <template #default="{ item, index }">
    <button class="row">{{ index + 1 }} {{ item.title }}</button>
  </template>
</VirtualList>
```

- **Um elemento por item** no slot. Ele é medido, então linhas podem ter alturas diferentes; `estimatedHeight` vale até a medição.
- **Sem margem vertical** nas linhas (use padding ou borda), senão a posição calculada se desalinha.
- **Estado por binding**, nunca mexendo no DOM: linhas nascem durante a rolagem.
- **Para mostrar um item distante**, `list.scrollToIndex(index, 'center')`; não procurar a linha com `querySelector`.
- A linha com foco e as de `keep` continuam renderizadas fora da tela (o controle da TV e o menu de contexto voltam para elas).
- `overscan` (8) é o que o controle da TV tem para andar além da borda; `threshold` (60): abaixo disso a lista é renderizada inteira.
- Quem rola pode ser qualquer ancestral (a caixa da lista no desktop e na TV, a página no celular).
- Seletores CSS não podem contar com as linhas como filhas diretas da caixa, nem com `:nth-child`.
- Limite: a busca do navegador (Ctrl+F) e leitores de tela só enxergam as linhas renderizadas (a fila informa `aria-posinset`/`aria-setsize`).

## Ideias futuras (planejado, nada implementado)

### Modo comércio (2026-11-27)

Para estabelecimentos (bar, loja, academia) com o VibeDeck numa TV: no modo só visualizador da tela do player, além do visualizador e da faixa atual, aparecem anúncios do próprio estabelecimento.

- **Sem tocar na música:** os anúncios são só imagem (ou vídeo sem som). Não pausam, não abaixam o volume, não mudam a fila nem a ordem das faixas.
- **Quando aparecem:** só no modo ocioso (15 s sem entrada). Qualquer entrada do controle volta aos controles, como hoje.
- **Onde ficam:** numa área reservada da tela ocioso, sem cobrir a capa e o título da faixa, e dentro da margem de segurança da TV.
- **Conteúdo:** imagens escolhidas pelo dono, com tempo de exibição e rotação configuráveis. A primeira versão pode usar arquivos locais, sem depender de rede.
- **Ativação:** desligado por padrão, numa opção própria das configurações. Fora do modo comércio, nada muda.
- **A decidir:** formato aceito (imagem, vídeo mudo), proporção da área, se os anúncios dividem a tela com o visualizador ou se alternam com ele, e se há agendamento por horário.

## Descobrir (rádios de artista e música)

- **Nome:** na tela é "Descobrir" (lista "Descoberta: nome"); no código e nos logs continua `radio`. É o "Mix" do YouTube Music: o artista misturado a outros. Para ouvir só o artista há "Reproduzir" e "Aleatório", que usam a lista de músicas que o serviço entrega (80 a 150 faixas nas consultas sem conta), nem sempre o catálogo inteiro.
- **Onde:** botão "Descobrir" na página do artista (quando o YouTube Music oferece) e "Descobrir a partir desta" no menu de uma música do YouTube.
- **Como:** toca como uma lista (`home:radio-<id>`). Quem a mantém é o Rust (`youtube_radio.rs`), não a tela, para seguir com a tela apagada.
- **Janela:** até 3 blocos de cerca de 50 faixas. A fila fica parada enquanto a pessoa vai e volta. Só ao chegar à última entra o bloco seguinte (pedido quando faltam 10) e, passando de 3, sai o mais antigo. A faixa atual não muda; as adicionadas à mão saem junto com o que está em volta.
- **Sem fim:** lembra as últimas 1000 faixas para não repetir; sem novidade ou sem rede, espera cada vez mais (30 s até 10 min); sem continuação, pede a rádio de novo.
- **Tela atrasada:** a fila que a tela envia (tocar, repetir, editar) é conciliada antes de entrar no player: o que saiu não volta e o bloco que ela não viu não se perde. Escolher uma faixa que acabou de sair mantém ela e as anteriores até a janela andar.
- **Interface:** só a rádio pode ter a fila encolhida na mesma geração (`player-sync.ts`). Não há "repetir a lista"; repetir a faixa continua.
- **Limite:** depois de fechar o app, a fila restaurada não volta a andar.
- **Lista virtual:** quando a janela solta um bloco a lista encolhe; o intervalo desenhado é limitado ao fim (`virtual-window.ts`). Sem isso, uma linha inexistente quebrava o desenho e a tela parava de acompanhar o player.
- **Conferido no Windows:** pular à frente sem cortar; cinco viradas (50, 99, 148 e 147 estável) com a tela igual ao player; voltar e avançar sem mudar a fila; escolha na lista da rádio (layout de celular); repetição só desligada ou faixa; menu da fila (tocar, tocar a seguir). Falta Android com tela apagada, toque longo no celular e TV.

## Avisos (toasts) e foco da busca

- `services/toasts.ts` (regras) e `components/ToastStack.vue` (tela). Um toast nunca pede decisão: para isso há diálogo.
- Tipos: `success`, `info`, `warning`, `error`, `loading`. `showToast` sem tipo continua sendo erro.
- Com `key`, o mesmo aviso muda de estado (rádio: abrindo → pronta ou erro). Texto repetido renova em vez de empilhar; no máximo 3.
- Tempo conforme o tipo e o tamanho do texto; 1,5x na TV; pausa com o mouse em cima.
- Desktop: canto inferior direito, ao lado do botão da fila, com fechar. Celular: acima do player, arrasta para o lado (o gesto não chega aos gestos da página). TV: canto superior direito, sem botão e sem foco.
- O anel de foco da busca fica na caixa inteira em todos os layouts (`shared/focus.css`).
- Futuro: ações no toast (ver playlist, tentar de novo, desfazer).

## Comportamento de app e menu da fila

- Menu do navegador bloqueado (`services/native-behaviour.ts`) e texto não selecionável (`shared/components.css`). Campos de digitação mantêm os dois, para colar; os logs continuam selecionáveis.
- As linhas da fila abrem o menu do app (clique direito, toque longo, controle). "Tocar" anda na fila; "Tocar a seguir" aparece quando faz sentido; não há "adicionar ao fim".
- Na lista da rádio que está tocando, escolher uma faixa só anda na fila (antes cortava as anteriores).

## Conta sem assinatura

- **Regra (2026-12-01):** com a conta confirmada como gratuita, o VibeDeck não usa o YouTube Music (tocar, faixas já baixadas, baixar, buscar, abrir playlists e navegar). Músicas locais seguem. O Rust (`youtube_plan.rs`) recusa; a tela só avisa (diálogo, com "Verificar de novo").
- **Sinal:** `LOGGED_IN` e `IS_SUBSCRIBER` da página inicial que o app já baixa (interface não oficial; uma conta de cada tipo conferida). Só `true`/`false` com login confirma "gratuita". Página ilegível mantém a última confirmação; sem nenhuma, não bloqueia e não chama de gratuita. Entrar ou sair da conta esquece a resposta.
- **Sincronização:** a recusa não é sessão quebrada: a conta segue conectada (dá para desconectar), sem novo login; o selo mostra "YouTube Music sem acesso".
- **Conferido no Windows com uma conta gratuita:** tocar, preparar, buscar, artista, descoberta, playlists e Home recusados; aviso ao abrir. **Não conferido:** Android (inclusive a notificação de download), TV e faixa já baixada.

## Header e conta (2026-12-01)

- **Um botão de conta** (`components/AccountHub.vue`) no lugar do cartão da conta e do indicador de sincronização. O selo do avatar muda de forma e cor (tudo certo, sincronizando, sem acesso, problema), com um texto ao lado quando há algo em andamento ou errado; sem conta, vira o botão Conectar. O painel traz playlists, preparo, problemas, Trocar conta (desconecta e pede outra) e Desconectar. Mostra a foto e o nome da conta (`youtube_profile.rs`, pelo `account_menu`, interface não oficial), pedidos também para conta sem assinatura: é a única consulta fora da trava. Só nome e foto saem do Rust (sem e-mail), ficam na memória, não vão para os logs e são esquecidos ao sair; sem eles, fica o ícone e "Conta Google".
- **Configurações** é um ícone; os **logs** abrem em Configurações, na seção de desenvolvedor (e no menu lateral em janelas estreitas).
- **Celular:** só o avatar no topo; sem acesso, uma faixa abaixo dele. **TV:** no menu lateral, cartão com o estado por escrito (avatar centrado no menu recolhido).
- **Recusa por assinatura:** o `showToast` troca o código (ou a frase) por um aviso amigável, com rosto triste.
- **Conferido no Windows** no estado sem acesso (celular e TV simulados); os outros estados, só por teste. Falta aparelho real e o tema claro.

## Controles gerais do visualizador (2026-12-01)

- **Gaveta do topo** com lingueta, à direita para não cobrir capa, título e artista (também com a letra aberta). Abre e fecha pela lingueta; Esc fecha; o app lembra se estava aberta. Só no modo desenvolvedor.
- **Colunas:** Geral, o visualizador aberto e Frequências (mascote), em cartões. Cabeçalho e título de cada coluna ficam parados; cada coluna rola sozinha, esmaecendo no pé quando há mais.
- **Controles** (`ControlSlider.vue`): valor em destaque quando difere do padrão, clique no valor para digitar, duplo clique no controle volta ao padrão. Frequências (`FrequencyRangeControl.vue`) em faixas coloridas com escala logarítmica (só o curso do controle; os valores continuam em Hz).
- **Cobras e luzes:** botões numerados escolhem o item editado; faixa e direção em três opções; Duplicar põe a cópia um passo ao lado.
- **Restaurar e Desfazer:** por seção ou tudo o que a gaveta mostra, e remover item, sem confirmação, com Desfazer por 8 s (um passo; some ao trocar de visualizador). Os de Geral valem para todos os visualizadores. Os padrões ficam em `visualizers/visualizer-defaults.ts`.
- **Hz → bandas** (`visualizers/audio-bands.ts`): espelha as 32 bandas de `update_spectrum` (Rust), logarítmicas por bin da FFT de 2048; um teste de cada lado guarda a mesma tabela. Vale para o mascote, a resposta das serpentes e a dica do espectrograma. Limites: bins de ~23 Hz (as primeiras bandas se repetem e contam uma vez) e 48 kHz fixo (em 44,1 kHz os Hz reais são 8% menores). Até 2026-12-01 a faixa de graves lia ~164–915 Hz; o ganho da batida ainda não foi reajustado com música.

- **Mascote "Novo" (padrão desde 2026-12-01, com Descida rápida; vale com ou sem modo desenvolvedor, que só guarda os controles, o gráfico e os indicadores):** padrões Suavização 0, Movimento 2 (de Geral, valem para todos os visualizadores) e faixas 20–359 Hz (vermelho, "Bass"), 359–5000 Hz (verde, "Energia") e 5–20 kHz (roxo, "Voz"). Ajustes já salvos continuam. Falta medir no celular e na TV. `src-tauri/src/audio/onsets.rs` acha ataques nas faixas de Frequências dos controles — Bass, Voz e Energia, enviadas por `set_audio_onset_ranges` — (quanto o espectro subiu, contra o valor típico do último ~1 s — medianas, para uma sequência rápida não levantar o próprio limite —, e ao menos 25% do pico recente; intervalo mínimo ~107 ms; silêncio não dispara) e conta-os em cada análise; o comando `get_audio_onsets` devolve contagem, força e presença, então a tela não perde ataques. Cada arco tem a própria profundidade (mola, em `mascot-onset-response.ts`), o da frente é desenhado por cima, e três indicadores com contagem mostram o que disparou. Testado com batidas geradas; falta avaliar com música. As serpentes continuam na lógica clássica. Todo ataque salta pelo menos 75% do máximo (a força só soma o resto). **Gráfico dos disparos** (botão no cabeçalho da gaveta, não é lembrado; no Clássico também mostra o que o detector vê): por faixa, quanto subiu, o limite e cada disparo nos últimos ~6 s (`get_audio_onset_trace`), com Congelar. **Limite atual / Descida rápida** (cartão Mascote, lembrado): a segunda usa o menor entre o cálculo do último ~1 s e o do último ~0,2 s (inspirado no CFAR "menor das janelas") e solta o pico antigo mais depressa quando ~0,5 s não chegam à metade dele. Num teste com ruído, após um trecho forte a atual ouviu 0 de 5 batidas fracas e a rápida 4 de 5. **Direto (sem limite):** terceiro modo em teste; cada arco segue a própria curva (a subida contra o pico recente, campo `drive`), sem decidir o que é disparo; o gráfico e os indicadores não mostram limite nem contagem.

## Tema por cores de função (2026-12-01)

- **Papéis** em `styles/shared/tokens.css` (superfície, texto, borda, destaque, seleção, seletor, chave): o escuro tem os valores que o app já usava; o claro é o conceito **Papel**, escolhido entre três. Um tema é só outro conjunto de valores, em `data-theme` no `<html>` (vale para o que é desenhado fora da raiz do app). No claro o limão é só preenchimento com texto escuro; linhas e controles usam `--accent-line`, mais escuro.
- **Migrado:** configurações (`styles/shared/settings.css`), `SegmentedControl.vue`, Áudio e Atualizações. `styles/theme-tokens.test.ts` impede cor fixa e `.light-theme` nos arquivos migrados e mede o contraste do claro (4,5 texto, 3 estado de controle); o escuro não é cobrado.
- **Também migrado:** menu lateral, busca e cabeçalho (`styles/shared/navigation.css`), conta (`sync-indicator.css`) e conectividade (`connectivity.css`), com as regras de cor do menu em `tv.css` e `mobile.css`. No claro o logo é `public/vibedeck-logo-light.png` (a palavra em tinta escura e verde mais escuro; o símbolo não muda). No escuro alguns cinzas quase iguais viraram o mesmo papel.
- **Também migrado:** Início (o destaque mistura a cor da capa com o fundo do tema), busca, artista, listas de faixas, Fontes e cartões de playlist, e os downloads. O que é desenhado sobre capas usa os papéis `--media-*`, iguais nos dois temas. Em `components.css` o teste cobra só as regras das listas.
- **Também migrado:** avisos, menu de contexto, aviso de atualização, carregamento, fila e barra do player.
- **Players e visualizadores** seguem o tema escolhido no computador, no celular e na TV, incluindo letras e controles: não há mais telas sempre escuras. O que é desenhado em canvas não lê as funções de cor do CSS; as duas paletas ficam em `src/visualizers/visualizer-palette.ts`, e um desenho parado é refeito quando o tema muda. Só o que fica sobre uma capa mantém as mesmas cores nos dois temas (`--media-*`).
- **Gaveta de visualizadores** (só no visualizador do computador): fica ao lado da de controles, aparece para todos (a de controles continua só no modo desenvolvedor) e apenas uma das duas abre por vez. As prévias só são montadas com a gaveta à vista.
- **Letra acompanhando a música:** todas as linhas são dispostas no tamanho da linha cantada e as demais só são desenhadas menores (`scale`), para nada quebrar de novo na troca. A rolagem tem curva própria (600 ms) e para quando a pessoa rola; na TV as poucas linhas deslizam. Com "reduzir movimento", a troca é imediata.
- **Fora de propósito ou pendente:** letras, gaveta do visualizador, capa ampliada e logs continuam com cores próprias; falta conferir no tema claro o player expandido do celular, as letras e os diálogos.

## Letras

- **Fontes:** o Rust (`src-tauri/src/lyrics/`) tem um arquivo por provedor, cada um com o seu conversor, e uma limpeza única. YouTube Music primeiro; sem letra com tempo, LRCLIB (opção na tela, ligada por padrão; ela recebe artista, título e duração). A letra não vai para o disco nem para os logs. As duas interfaces são lidas sem acordo com os fornecedores: conferir os termos antes de publicar.
- **Segurança:** a letra é sempre texto (`{{ }}`, nunca `v-html`).
- **Tela:** `services/lyrics.ts` é o ponto único: busca só quando algo mostra a letra, não repete o pedido, descarta resposta atrasada, não aplica resposta inválida e, na falha, tenta após 3, 10 e 30 s.
- **Desktop:** gaveta à direita (botão de microfone no player); acima de 1100 px divide o espaço, abaixo passa por cima. Clique na linha vai ao trecho; ao rolar, aparece "Voltar à linha atual". Fila e letra se excluem.
- **Celular:** tela própria sobre o player, com a capa desfocada. No player expandido, fora da capa, arrastar para a direita abre a letra e para a esquerda volta (ou abre a fila); há também a marca "Letra" na borda esquerda. No modo só visualizador, uma faixa mostra a linha atual e a próxima.
- **TV:** botão "Letra" à direita dos controles e painel não focável no terço direito, lembrado entre aberturas; a fila, ao entrar, passa por cima. É o espaço que o modo comércio vai disputar.
- **Transições:** gaveta e painel da TV pela direita, tela do celular pela esquerda; desligadas com redução de movimento. As linguetas Letra e Fila têm o mesmo tamanho e o mesmo movimento, espelhado.
- **Visualizador do desktop:** fica abaixo do player (entra por trás dele) e cede espaço à letra; fecha ao trocar para o layout de celular ou TV.
- **Conferido no Windows (celular e TV simulados):** falta aparelho real (gesto junto à borda no Android, desempenho do desfoque no G35, controle da TV).

## Textos e idiomas

- Todo texto que a pessoa lê vem de `src/i18n/pt-BR.ts` (idioma de origem) e `en.ts`, por identificador `área.nome`. Variáveis são `{nome}`; contagens têm as formas `.one` e `.other` e usam `tn`. Em componente ou serviço, use `t` de `src/i18n/current.ts`; texto guardado em estado não muda de idioma, então guarde o identificador. A migração é por área: `src/i18n/i18n.test.ts` impede texto fixo nos componentes já migrados.
- **Mensagens nativas:** o Rust devolve um identificador (`native.área.nome`, com `|chave=valor` quando o texto precisa), traduzido num único ponto, `src/services/native.ts`, por onde passam os comandos; um teste exige texto para todo identificador escrito no Rust. As notificações do Android usam `res/values` (português) e `res/values-en`, no idioma escolhido no app, que `AppLanguage.kt` guarda. O conteúdo do próprio YouTube Music continua no idioma em que o app o pede (português).
